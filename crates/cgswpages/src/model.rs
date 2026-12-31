//! The declared inputs: the field vocabulary and the catalogue (cgsw), the meta-designs and the
//! looks (cdsw), the site and its pages (cwb*). Everything is data; this module only reads it.

use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::Error;

/// Where a field's value comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// Read by machine from the forge and the repository; never in a page file.
    Derive,
    /// A small closed decision (a classifier or the volume model choosing from `options`).
    Decide,
    /// Text written by the volume model under the field's rules.
    Fill,
}

/// The hard rules of one text value.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub min: Option<usize>,
    pub max: Option<usize>,
    /// The value must occur verbatim (whitespace-normalised) in this source; only `readme`.
    pub verbatim: Option<String>,
}

/// One field of the vocabulary: defined once, referenced by sections and by the MCP answers.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    pub source: Source,
    #[serde(default)]
    pub help: String,
    #[serde(default)]
    pub min: Option<usize>,
    #[serde(default)]
    pub max: Option<usize>,
    #[serde(default)]
    pub options: Vec<String>,
    /// A list of exactly this many items, each with the rules in `item`.
    #[serde(default)]
    pub items: Option<usize>,
    #[serde(default)]
    pub item: BTreeMap<String, Rule>,
    /// The text must not contain the project's name (a problem is the reader's, not ours).
    #[serde(default)]
    pub no_name: bool,
    /// Every inline code span (`...`) must occur verbatim in the README or the derived facts.
    #[serde(default)]
    pub code_verbatim: bool,
    /// Rendered only into the MCP answers, never on the page ("how to apply").
    #[serde(default)]
    pub mcp_only: bool,
    /// The MCP answers render it (what, why), so every page carries it whatever its sections.
    #[serde(default)]
    pub mcp: bool,
}

/// A section of the catalogue: one concrete building block of a page.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SectionDecl {
    pub kind: String,
    pub label: String,
    pub about: String,
    pub needs: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Section {
    pub name: String,
    pub decl: SectionDecl,
    pub template: String,
    pub css: String,
}

/// The catalogue and the vocabulary, as loaded from a cgsw checkout.
#[derive(Debug, Clone)]
pub struct Catalogue {
    pub fields: BTreeMap<String, Field>,
    pub sections: BTreeMap<String, Section>,
    pub skeleton: String,
    pub twin: String,
    /// The SVG template of the preview card and the fonts it is drawn with (`platform/fonts/*.ttf`).
    pub card_svg: String,
    pub fonts: Vec<Vec<u8>>,
    /// The platform's own stylesheet (the agents' strip); tokens only, like the sections'.
    pub platform_css: String,
    pub contacts: Contacts,
}

/// The ONE contacts declaration, `contacts.yaml`.
#[derive(Debug, Clone, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Contacts {
    pub header: ContactHeader,
    /// Channel kind to URL (calendar, signal, whatsapp, ...).
    #[serde(default)]
    pub social: BTreeMap<String, String>,
    #[serde(default)]
    pub project: Option<ProjectContact>,
}

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct ContactHeader {
    pub phone: String,
    pub email: String,
    pub location: String,
}

/// Added per page by the platform; `{project}` is the project's name as the page shows it.
#[derive(Debug, Clone, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectContact {
    pub email: String,
}

/// A contact channel kind as the design declares it: label and icon.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChannelKind {
    pub label: String,
    pub icon: String,
    /// The prefix that turns a value into a link (`tel:`, `mailto:`); none for plain URLs.
    #[serde(default)]
    pub link: Option<String>,
}

/// A meta-design: the sections a group of pages takes, and how much the pages may vary.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Meta {
    pub name: String,
    /// The catalogue version the meta was made against.
    pub catalogue: u32,
    pub group: Group,
    pub sections: Vec<String>,
    pub bounds: Bounds,
    pub context: String,
    pub exemplar: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub family: String,
}

/// The uniformity bounds: everything the generator may vary between pages of the group.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bounds {
    /// Hue range in OKLCH degrees.
    pub hue: [f64; 2],
    pub chroma: f64,
    pub radius: Vec<String>,
    pub pattern: Vec<String>,
    /// Whether equivalent sections may be swapped between pages (milestone 1: refused when true).
    #[serde(default)]
    pub swap: bool,
}

/// The shape sets of the look: names to CSS values.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shapes {
    pub radius: BTreeMap<String, String>,
    pub pattern: BTreeMap<String, String>,
    /// Background and text of both modes, for the contrast solver.
    pub background: Modes,
    pub forbid: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Modes {
    pub light: String,
    pub dark: String,
}

/// The design checkout: looks, shapes, metas, context and exemplars.
#[derive(Debug, Clone)]
pub struct Design {
    pub root: PathBuf,
    pub revision: String,
    pub base_css: String,
    pub shapes: Shapes,
    pub metas: BTreeMap<String, Meta>,
    pub marks: BTreeMap<String, String>,
    /// Contact channel kinds: label, icon file name, link prefix.
    pub kinds: BTreeMap<String, ChannelKind>,
}

/// The content site (`cwb*`).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Site {
    pub site: SiteHead,
    pub page: Vec<PageEntry>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteHead {
    /// `{name}` and `{family}` are replaced.
    pub address: String,
    /// Families whose short form `{name}.{family}.corbet.ch` is the main address.
    #[serde(default)]
    pub short: Vec<String>,
    /// The cdsw commit the pages are built with; the build refuses any other.
    pub design_rev: String,
}

/// One toggled page: the variable that says this repository gets a page.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageEntry {
    pub name: String,
    pub repo: String,
    pub meta: String,
}

impl Site {
    pub fn host(&self, name: &str, family: &str) -> String {
        if self.site.short.iter().any(|f| f == family) {
            format!("{name}.{family}.corbet.ch")
        } else {
            self.site
                .address
                .replace("{name}", name)
                .replace("{family}", family)
        }
    }
}

fn read(p: &Path) -> Result<String, Error> {
    std::fs::read_to_string(p).map_err(|e| Error::new("read", format!("{}: {e}", p.display())))
}

fn toml_file<T: for<'de> Deserialize<'de>>(p: &Path) -> Result<T, Error> {
    toml::from_str(&read(p)?).map_err(|e| Error::new("parse", format!("{}: {e}", p.display())))
}

fn subdirs(p: &Path) -> Result<Vec<PathBuf>, Error> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(p)
        .map_err(|e| Error::new("read", format!("{}: {e}", p.display())))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    v.sort();
    Ok(v)
}

impl Catalogue {
    /// Reads `fields.toml`, `contact.toml`, `platform/` and every `catalogue/<kind>/<name>/`.
    pub fn load(root: &Path) -> Result<Self, Error> {
        let fields: BTreeMap<String, Field> = toml_file(&root.join("fields.toml"))?;
        // A copy of this repository without its own `contacts.yaml` reads the invented example.
        let mut cpath = root.join("contacts.yaml");
        if !cpath.exists() {
            cpath = root.join("contacts.example.yaml");
        }
        let contacts: Contacts = serde_saphyr::from_str(&read(&cpath)?)
            .map_err(|e| Error::new("parse", format!("{}: {e}", cpath.display())))?;
        if !contacts.header.email.contains('@') {
            return Err(Error::new(
                "contact",
                "header.email is not a mail address".into(),
            ));
        }
        for (k, url) in &contacts.social {
            if !url.starts_with("https://") {
                return Err(Error::new(
                    "contact",
                    format!("social.{k} is not an https URL"),
                ));
            }
        }
        let mut sections = BTreeMap::new();
        for kind_dir in subdirs(&root.join("catalogue"))? {
            for dir in subdirs(&kind_dir)? {
                let kind = kind_dir
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default();
                let short = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
                let name = format!("{kind}.{short}");
                let decl: SectionDecl = toml_file(&dir.join("section.toml"))?;
                if decl.kind != kind {
                    return Err(Error::new(
                        "catalogue",
                        format!("{name}: kind {} is not its folder {kind}", decl.kind),
                    ));
                }
                for f in &decl.needs {
                    if !fields.contains_key(f) {
                        return Err(Error::new(
                            "catalogue",
                            format!("{name} needs {f}, which is not in fields.toml"),
                        ));
                    }
                }
                let css = read(&dir.join("section.css")).unwrap_or_default();
                sections.insert(
                    name.clone(),
                    Section {
                        name,
                        decl,
                        template: read(&dir.join("page.html"))?,
                        css,
                    },
                );
            }
        }
        Ok(Self {
            fields,
            sections,
            skeleton: read(&root.join("platform/page.html"))?,
            twin: read(&root.join("platform/twin.md"))?,
            card_svg: read(&root.join("platform/card.svg"))?,
            fonts: {
                let mut names: Vec<PathBuf> = std::fs::read_dir(root.join("platform/fonts"))
                    .map_err(|e| Error::new("read", format!("platform/fonts: {e}")))?
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|x| x == "ttf"))
                    .collect();
                names.sort();
                names
                    .iter()
                    .map(|p| {
                        std::fs::read(p)
                            .map_err(|e| Error::new("read", format!("{}: {e}", p.display())))
                    })
                    .collect::<Result<_, _>>()?
            },
            platform_css: read(&root.join("platform/page.css"))?,
            contacts,
        })
    }

    /// The generated index a top model reads to pick sections: kind, label, about, needs.
    pub fn index(&self) -> Value {
        let mut by_kind: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
        for s in self.sections.values() {
            by_kind.entry(&s.decl.kind).or_default().push(serde_json::json!({
                "name": s.name, "label": s.decl.label, "about": s.decl.about, "needs": s.decl.needs }));
        }
        serde_json::to_value(by_kind).unwrap_or(Value::Null)
    }
}

impl Design {
    /// Reads a cdsw checkout: `rules/looks/`, `rules/metas/`, `rules/marks/`.
    pub fn load(root: &Path) -> Result<Self, Error> {
        // The revision counts only when the design is the top of its own checkout (a fixture
        // folder inside another repository has none).
        let revision = std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["rev-parse", "--show-toplevel", "HEAD"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| {
                let out = String::from_utf8_lossy(&o.stdout).into_owned();
                let mut lines = out.lines();
                let top = std::fs::canonicalize(lines.next()?).ok()?;
                (top == std::fs::canonicalize(root).ok()?)
                    .then(|| lines.next().unwrap_or_default().to_owned())
            })
            .unwrap_or_default();
        let mut metas = BTreeMap::new();
        for e in std::fs::read_dir(root.join("rules/metas"))
            .map_err(|e| Error::new("read", e.to_string()))?
        {
            let p = e.map_err(|e| Error::new("read", e.to_string()))?.path();
            if p.extension().and_then(|x| x.to_str()) == Some("toml") {
                let m: Meta = toml_file(&p)?;
                metas.insert(m.name.clone(), m);
            }
        }
        let mut marks = BTreeMap::new();
        for e in std::fs::read_dir(root.join("rules/marks"))
            .map_err(|e| Error::new("read", e.to_string()))?
        {
            let p = e.map_err(|e| Error::new("read", e.to_string()))?.path();
            if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                marks.insert(stem.to_owned(), read(&p)?);
            }
        }
        let kinds: BTreeMap<String, ChannelKind> =
            toml_file(&root.join("rules/contact/kinds.toml"))?;
        for (k, kind) in &kinds {
            if !root.join("rules/contact/icons").join(&kind.icon).exists() {
                return Err(Error::new(
                    "contact",
                    format!("kind {k}: icon {} is missing", kind.icon),
                ));
            }
        }
        Ok(Self {
            kinds,
            revision,
            base_css: read(&root.join("rules/looks/base.css"))?,
            shapes: toml_file(&root.join("rules/looks/shapes.toml"))?,
            metas,
            marks,
            root: root.to_owned(),
        })
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }
}

/// A page file: the decide and fill fields, by field name.
pub type PageData = BTreeMap<String, Value>;

pub fn load_site(root: &Path) -> Result<Site, Error> {
    toml_file(&root.join("site.toml"))
}

pub fn load_page(root: &Path, name: &str) -> Result<PageData, Error> {
    let p = root.join("pages").join(format!("{name}.yaml"));
    parse_page(&read(&p)?).map_err(|e| Error::new("parse", format!("{}: {e}", p.display())))
}

/// Parses a page file: a YAML mapping of field names to values.
pub fn parse_page(text: &str) -> Result<PageData, String> {
    serde_saphyr::from_str(text).map_err(|e| e.to_string())
}
