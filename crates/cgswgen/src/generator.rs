#![forbid(unsafe_code)]

//! The `cgsw` (`web.page`) implementation of `cgs::kit::Generator`.

use std::collections::BTreeMap;

use cgs::descriptions::{FieldAdjustment, Uses};
use cgs::faces::Fonts;
use cgs::kit::{Check, Generator, Made, MadeOutput, Make};
use cgs::noun::{By, Declaration, Determinism, KindDecl, MarkDecl, MarkKind, Pixels, Styles};
use cgs::tools::ToolCatalog;
use cgs::{CONTRACT, Refusal, Result};
use serde_json::{Map, Value, json};

use crate::brief::{self, KIND_WEB, WebPageBrief};
use crate::checks::{self, UniqueTempDir};
use crate::design_files;
use crate::manifest::WebManifest;
use crate::plan;
use crate::render;
use crate::tone;

pub const USES_TOML: &str = include_str!("../../../uses.toml");
pub const TOOLS_DEFAULT_TOML: &str = include_str!("../../../tools/default.toml");
pub const TOOL_CATALOGUE_TOML: &str = include_str!("../../../tools/catalogue/tool.toml");
pub const MISTAKES_MD: &str = include_str!("../../../skill/mistakes.md");

/// Web-page generator (`web.page`) backed by `cgsw`'s `catalogue` tool port.
#[derive(Clone, Copy, Debug, Default)]
pub struct WebPage;

impl Generator for WebPage {
    fn declaration(&self) -> Declaration {
        Declaration {
            contract: CONTRACT,
            letter: "w".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            kinds: vec![KindDecl {
                kind: KIND_WEB.to_owned(),
                brief: brief::schema_for(KIND_WEB).expect("valid web.page brief schema"),
                styles: Styles::none(),
                presets: BTreeMap::new(),
                determinism: Determinism::Repeatable,
                needs: vec![
                    "text.passage".to_owned(),
                    "text.short".to_owned(),
                    "text.script".to_owned(),
                    "image.picture".to_owned(),
                    "graphic.chart".to_owned(),
                    "graphic.diagram".to_owned(),
                    "graphic.icon".to_owned(),
                    "graphic.card".to_owned(),
                    "graphic.markup".to_owned(),
                ],
                marks: vec![MarkDecl::new("section", MarkKind::Place)],
                rough: true,
            }],
            checks: checks::declared(),
        }
    }

    fn takes_files(&self) -> bool {
        true
    }

    fn corrects_itself(&self) -> bool {
        false
    }

    fn uses(&self) -> Result<Option<Uses>> {
        Uses::from_toml(USES_TOML).map(Some)
    }

    fn tools(&self) -> Result<Option<ToolCatalog>> {
        ToolCatalog::from_texts(TOOLS_DEFAULT_TOML, &[("catalogue", TOOL_CATALOGUE_TOML)]).map(Some)
    }

    fn mistakes(&self) -> Result<Option<String>> {
        Ok(Some(MISTAKES_MD.to_owned()))
    }

    fn build_commit(&self) -> Option<&'static str> {
        option_env!("CGS_BUILD_COMMIT")
    }

    fn checks(&self) -> Vec<Box<dyn Check>> {
        checks::all()
    }

    fn assemble(&self, make: &Make<'_>) -> Result<Made> {
        if make.order.kind != KIND_WEB {
            return Err(Refusal::invalid(format!(
                "cgsw makes no kind {:?}",
                make.order.kind
            )));
        }

        let brief = WebPageBrief::from_map(&make.order.brief, make.order.rough)?;
        let rights = brief.rights.to_cgs_rights();

        let Some(tool) = make.tool else {
            return Err(Refusal::unavailable(
                "catalogue tool port is unavailable (make.tool is None)",
            ));
        };
        // Compile plan and contract parts (through Make::parts when present), then render via ToolsPort.
        let mut compiled = plan::compile(make)?;
        // The card is drawn in the faces the page names, taken from the design with the logo.
        let fonts = Fonts::new(make.design, make.inputs)?;
        let mut adjustments = design_files::take(&mut compiled.plan, make.design, &fonts)?;
        adjustments.extend(compiled.plan.numbers().1);
        let work = UniqueTempDir::new("tool-work")?;
        design_files::write(&compiled.plan, work.path())?;
        let built = tool.build(&compiled.plan, work.path())?;
        let manifest = built.read_file("manifest.json")?;
        // The faces the page brings are the files the manifest lists beside the fixed ones. One
        // that is no manifest is the format check's to refuse.
        let mut faces = Vec::new();
        if let Ok(listed) = serde_json::from_slice::<WebManifest>(&manifest) {
            for file in listed.files {
                if file.path.starts_with("fonts/") {
                    faces.push(render::FaceFile {
                        bytes: built.read_file(&file.path)?,
                        path: file.path,
                        media_type: file.media_type,
                    });
                }
            }
        }
        // Only a tool that cuts faces says this.
        let uncut = built
            .read_file("result.json")
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .and_then(|result| serde_json::from_value(result.get("uncut")?.clone()).ok())
            .unwrap_or_default();
        let rendered = render::RenderedOutputs {
            page: built.read_file("index.html")?,
            twin: built.read_file("twin.md")?,
            card: built.read_file("card.png")?,
            answers: built.read_file("answers.json")?,
            manifest,
            faces,
            uncut,
        };

        let twin_text = String::from_utf8_lossy(&rendered.twin);
        let check_results = tone::evaluate_tone_entry_checks(
            &compiled.tone_guidance,
            &twin_text,
            make.entry_checks,
            Some(&compiled.plan.language),
        );

        let lang = compiled.plan.language.clone();
        let mut alt = compiled.plan.alt.clone().unwrap_or_default();
        if alt.is_empty() {
            alt.insert(
                lang.clone(),
                format!("{}: {}", compiled.plan.title, compiled.plan.tagline),
            );
        }

        let mut settings = Map::new();
        settings.insert(
            "plan".to_owned(),
            serde_json::to_value(&compiled.plan)
                .map_err(|e| Refusal::unavailable(format!("serialize plan settings: {e}")))?,
        );
        settings.insert("tool".to_owned(), json!(tool.to_ref()));

        adjustments.extend(rendered.uncut.into_iter().map(|face| FieldAdjustment {
            category: "look".to_owned(),
            field: face.field,
            requested: format!("{} cut to the page's characters", face.file),
            rendered: "the whole face".to_owned(),
            reason: face.why,
        }));

        let mut made = Made {
            outputs: vec![
                MadeOutput {
                    role: "page".to_owned(),
                    bytes: rendered.page,
                    media_type: "text/html".to_owned(),
                    pixels: None,
                    duration_ms: None,
                },
                MadeOutput {
                    role: "twin".to_owned(),
                    bytes: rendered.twin,
                    media_type: "text/markdown".to_owned(),
                    pixels: None,
                    duration_ms: None,
                },
                MadeOutput {
                    role: "card".to_owned(),
                    bytes: rendered.card,
                    media_type: "image/png".to_owned(),
                    pixels: Some(Pixels {
                        width: 1200,
                        height: 630,
                    }),
                    duration_ms: None,
                },
                MadeOutput {
                    role: "answers".to_owned(),
                    bytes: rendered.answers,
                    media_type: "application/json".to_owned(),
                    pixels: None,
                    duration_ms: None,
                },
                MadeOutput {
                    role: "manifest".to_owned(),
                    bytes: rendered.manifest,
                    media_type: "application/json".to_owned(),
                    pixels: None,
                    duration_ms: None,
                },
            ],
            alt,
            captions: Vec::new(),
            language: Some(lang),
            rights,
            people: Vec::new(),
            settings,
            prompt: None,
            seed: None,
            by: By::CODE,
            used_fields: compiled.used_fields,
            not_followed: compiled.not_followed,
            adjustments,
            check_results,
            marks: compiled.plan.marks,
        };
        made.outputs
            .extend(rendered.faces.into_iter().map(|face| MadeOutput {
                role: "font".to_owned(),
                bytes: face.bytes,
                media_type: face.media_type,
                pixels: None,
                duration_ms: None,
            }));
        Ok(made)
    }
}
