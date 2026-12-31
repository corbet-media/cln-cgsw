//! What comes with the design and is drawn into the preview card and the page: the faces of the
//! card's text, and the brand's logo. The generator writes their files beside the plan and the
//! engine reads them there; the plan itself only names them.

use std::path::Path;

use cgs::descriptions::FieldAdjustment;
use cgs::door::{Bundle, HeldFile};
use cgs::faces::{Face, Font, Fonts, Weight};
use cgs::mark::{self, Ground, Slot};
use cgs::noun::Digest;
use cgs::{Refusal, Result, below};
use cgs_design::ground_of;
use serde::{Deserialize, Serialize};

use crate::plan::WebPagePlan;
use crate::render;

/// The files themselves.
#[derive(Clone, Debug, Default)]
pub struct Held {
    /// The face of the card's headline: the page's `look.display-face`.
    pub headline: Option<Font>,
    /// The face of the card's other lines: the page's `look.body-face`.
    pub text: Option<Font>,
    /// The brand's logo for the card's ground, the wide form before the square one.
    pub card_logo: Option<HeldFile>,
    /// The square form for the page's ground: it stands where the page has a mark beside its name.
    pub mark: Option<HeldFile>,
    /// The square form drawn for dark grounds, where the page is light and it is another file.
    pub mark_dark: Option<HeldFile>,
    /// The wide form, for a brand that has no square one: it stands for mark and name together.
    pub wordmark: Option<HeldFile>,
    /// The families the page itself asks for and can be given: it brings them to its reader.
    pub page: Vec<Font>,
}

/// Their names, as the plan lists them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    /// [`Held::headline`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headline: Option<ListedFont>,
    /// [`Held::text`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<ListedFont>,
    /// [`Held::card_logo`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_logo: Option<ListedFile>,
    /// [`Held::mark`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<ListedFile>,
    /// [`Held::mark_dark`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark_dark: Option<ListedFile>,
    /// [`Held::wordmark`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wordmark: Option<ListedFile>,
    /// [`Held::page`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub page: Vec<ListedPageFont>,
}

/// A family the page brings, its files in `fonts/` beside the plan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedPageFont {
    pub family: String,
    /// Says whether a face may be cut to the page's characters.
    pub licence: String,
    pub faces: Vec<ListedFace>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedFace {
    pub file: String,
    /// The weights it serves.
    pub from: u16,
    pub to: u16,
    pub italic: bool,
    pub media_type: String,
}

/// A family whose files lie in `fonts/` beside the plan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedFont {
    /// The name in the files themselves, which the card's picture asks for.
    pub family: String,
    /// Each file with the weights it serves.
    pub faces: Vec<(String, u16, u16)>,
}

/// A file beside the plan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedFile {
    /// Its name there.
    pub file: String,
    /// `image/svg+xml` or `image/png`.
    pub media_type: String,
}

/// Takes the card's faces and the brand's logo out of the design into `plan`, and tells which
/// families were passed over.
pub fn take(
    plan: &mut WebPagePlan,
    design: &Bundle,
    fonts: &Fonts,
) -> Result<Vec<FieldAdjustment>> {
    let mut told: Vec<FieldAdjustment> = Vec::new();
    let look = &plan.style.look;
    let lists = [
        ("look.display-face", &look.display_face),
        ("look.body-face", &look.body_face),
    ];
    let mut taken = Vec::new();
    for (field, list) in lists {
        let picked = fonts.pick(field, list).ok_or_else(|| {
            Refusal::unavailable(format!("{field}: the design has no font file for {list:?}"))
        })?;
        // The page goes on to name the look's own list, which a reader may have installed; this
        // says what the card is drawn in.
        if let Some(adjustment) = picked.adjustment(field) {
            told.push(adjustment);
        }
        taken.push(picked.font.clone());
    }
    let files = design.files("brand");
    let ground = ground_of(&plan.style.ground);
    // A file without a size of its own cannot be laid out: said, and the name stays.
    let mut sized = |slot, ground| {
        let file = mark::pick(files, slot, ground)?;
        if mark::aspect(file).is_some() {
            return Some(file.clone());
        }
        // One file may be asked for more than one place; it is told once.
        let adjustment = mark::no_size(file, "the name as text");
        if !told.contains(&adjustment) {
            told.push(adjustment);
        }
        None
    };
    let card_logo = sized(Slot::Wide, ground).or_else(|| sized(Slot::Square, ground));
    let mark = sized(Slot::Square, ground);
    let mark_dark = match (&mark, ground) {
        (Some(light), Ground::Light) => {
            sized(Slot::Square, Ground::Dark).filter(|dark| dark.name != light.name)
        }
        _ => None,
    };
    let wordmark = if mark.is_some() {
        None
    } else {
        sized(Slot::Wide, ground)
    };
    // What a reader's browser draws is its own choice from the page's lists, so the page brings
    // the first family of each that there is a file of. The usual lists name kinds only
    // (`system-ui`), which no file answers: a page whose design says nothing brings nothing.
    let mut page: Vec<Font> = Vec::new();
    for list in [&look.display_face, &look.body_face, &look.mono_face] {
        if let Some(font) = fonts.first_named(list)
            && !page.iter().any(|held| held.family == font.family)
        {
            page.push(font.clone());
        }
    }
    if plan.style.web.faces_barred {
        told.extend(page.drain(..).map(|font| FieldAdjustment {
            category: "web".to_owned(),
            field: "font-loading".to_owned(),
            requested: font.family.clone(),
            rendered: "the reader's own faces".to_owned(),
            reason: format!(
                "font-loading is system-only; the page names {} and does not bring it",
                font.family
            ),
        }));
    }
    let mut taken = taken.into_iter();
    plan.held = Held {
        page,
        headline: taken.next(),
        text: taken.next(),
        card_logo,
        mark,
        mark_dark,
        wordmark,
    };
    plan.files = listed(&plan.held);
    told.extend(render::card_logo_below_min(plan));
    Ok(told)
}

fn listed(held: &Held) -> Listed {
    let font = |font: &Option<Font>| {
        font.as_ref().map(|font| ListedFont {
            family: font.family.clone(),
            faces: font
                .faces
                .iter()
                .map(|face| (face.file.clone(), face.weight.from, face.weight.to))
                .collect(),
        })
    };
    let file = |name: &str, file: &Option<HeldFile>| {
        file.as_ref().map(|file| {
            let kind = if file.media_type == "image/png" {
                "png"
            } else {
                "svg"
            };
            ListedFile {
                file: format!("{name}.{kind}"),
                media_type: file.media_type.clone(),
            }
        })
    };
    Listed {
        headline: font(&held.headline),
        text: font(&held.text),
        card_logo: file("card-logo", &held.card_logo),
        mark: file("mark", &held.mark),
        mark_dark: file("mark-dark", &held.mark_dark),
        wordmark: file("wordmark", &held.wordmark),
        page: held
            .page
            .iter()
            .map(|font| ListedPageFont {
                family: font.family.clone(),
                licence: font.licence.clone(),
                faces: font
                    .faces
                    .iter()
                    .map(|face| ListedFace {
                        file: face.file.clone(),
                        from: face.weight.from,
                        to: face.weight.to,
                        italic: face.italic,
                        media_type: face.media_type.clone(),
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// Writes the files of `plan` into `dir`, the folder the plan is written into.
pub fn write(plan: &WebPagePlan, dir: &Path) -> Result<()> {
    let folder = dir.join("fonts");
    below::ensure_dir(&folder)?;
    let card = [&plan.held.headline, &plan.held.text].into_iter().flatten();
    for font in card.chain(&plan.held.page) {
        for face in &font.faces {
            // The card and the page are often of the same family: its files are written once.
            if !folder.join(&face.file).exists() {
                below::write_file(&folder, &face.file, &face.bytes)?;
            }
        }
    }
    let held = &plan.held;
    let files = [
        (&plan.files.card_logo, &held.card_logo),
        (&plan.files.mark, &held.mark),
        (&plan.files.mark_dark, &held.mark_dark),
        (&plan.files.wordmark, &held.wordmark),
    ];
    for (listed, file) in files {
        if let (Some(listed), Some(file)) = (listed, file) {
            below::write_file(dir, &listed.file, &file.bytes)?;
        }
    }
    Ok(())
}

/// Reads the files the plan names from `dir`, the folder the plan lies in.
pub fn read(plan: &mut WebPagePlan, dir: &Path) -> Result<()> {
    let bytes = |rel: &str| {
        below::read_below(dir, rel)?
            .ok_or_else(|| Refusal::unavailable(format!("{rel}: not beside the plan")))
    };
    let font = |listed: &Option<ListedFont>| -> Result<Option<Font>> {
        let Some(listed) = listed else {
            return Ok(None);
        };
        let mut faces = Vec::new();
        for (file, from, to) in &listed.faces {
            let bytes = bytes(&format!("fonts/{file}"))?;
            faces.push(Face {
                file: file.clone(),
                weight: Weight {
                    from: *from,
                    to: *to,
                },
                italic: false,
                media_type: "font/ttf".to_owned(),
                digest: Digest::of(&bytes),
                bytes: bytes.into(),
            });
        }
        Ok(Some(Font {
            family: listed.family.clone(),
            level: String::new(),
            licence: String::new(),
            stands_for: Vec::new(),
            fields: Vec::new(),
            faces,
        }))
    };
    let file = |listed: &Option<ListedFile>| -> Result<Option<HeldFile>> {
        let Some(listed) = listed else {
            return Ok(None);
        };
        let bytes = bytes(&listed.file)?;
        Ok(Some(HeldFile {
            name: listed.file.clone(),
            media_type: listed.media_type.clone(),
            digest: Digest::of(&bytes),
            level: String::new(),
            bytes: bytes.into(),
        }))
    };
    let page_font = |listed: &ListedPageFont| -> Result<Font> {
        let mut faces = Vec::new();
        for face in &listed.faces {
            let bytes = bytes(&format!("fonts/{}", face.file))?;
            faces.push(Face {
                file: face.file.clone(),
                weight: Weight {
                    from: face.from,
                    to: face.to,
                },
                italic: face.italic,
                media_type: face.media_type.clone(),
                digest: Digest::of(&bytes),
                bytes: bytes.into(),
            });
        }
        Ok(Font {
            family: listed.family.clone(),
            level: String::new(),
            licence: listed.licence.clone(),
            stands_for: Vec::new(),
            fields: Vec::new(),
            faces,
        })
    };
    let held = Held {
        page: plan
            .files
            .page
            .iter()
            .map(page_font)
            .collect::<Result<_>>()?,
        headline: font(&plan.files.headline)?,
        text: font(&plan.files.text)?,
        card_logo: file(&plan.files.card_logo)?,
        mark: file(&plan.files.mark)?,
        mark_dark: file(&plan.files.mark_dark)?,
        wordmark: file(&plan.files.wordmark)?,
    };
    plan.held = held;
    Ok(())
}
