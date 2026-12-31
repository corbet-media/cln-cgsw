//! The preview card of a page: a 1200 x 630 PNG for link previews, drawn from an SVG template
//! (`platform/card.svg`) by resvg with the fonts of `platform/fonts/` and no system font, so the
//! same text always gives the same bytes. It carries only text the page already shows (the name,
//! the tagline, the family and the host) and is made after the output gate has passed, because the
//! scanners do not read a picture.

use minijinja::Environment;
use resvg::{tiny_skia, usvg};

use crate::vary;
use crate::Error;

pub const WIDTH: u32 = 1200;
pub const HEIGHT: u32 = 630;

/// The right edge the text must stay inside, in card pixels.
const RIGHT_LIMIT: f32 = 1110.0;
/// The one family of a site build's card, kept in `platform/fonts/`. A site build asks the door
/// for nothing (the web repositories call it as it is), so it has no design's faces to take; the
/// generator's card does take the page's. These files can go once a site build asks the door
/// (`--door`) and the web repositories pass it, which comes with the hand-over to web.
const FAMILY: &str = "Liberation Sans";

/// What a card shows: text of the page and its colours (`#RRGGBB`, solved by the variation).
#[derive(Debug, Clone)]
pub struct Card<'a> {
    pub name: &'a str,
    pub family_title: &'a str,
    pub tagline: &'a str,
    pub host: &'a str,
    /// The accent readable on the card's background.
    pub accent: &'a str,
    /// The background (the look's dark background).
    pub background: &'a str,
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Greedy word wrap at `max` characters per line; a word longer than a line stands alone.
pub fn wrap(text: &str, max: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(l) if l.chars().count() + 1 + word.chars().count() <= max => {
                l.push(' ');
                l.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

fn resolver(fonts: &[Vec<u8>]) -> usvg::FontdbResolver {
    let fonts = fonts.to_vec();
    usvg::FontdbResolver::new(move || {
        let mut db = usvg::fontdb::Database::new();
        for f in &fonts {
            db.load_font_data(f.clone());
        }
        db.set_sans_serif_family(FAMILY);
        db
    })
}

/// The text in the template and the sizes that fit.
fn svg(template: &str, c: &Card, title_size: u32, line_size: u32) -> Result<String, Error> {
    let bg = vary::parse_hex(c.background).ok_or_else(|| {
        Error::new(
            "card",
            format!("background {} is not #rrggbb", c.background),
        )
    })?;
    let fg = vary::hex(vary::readable_on(bg));
    let chars = (1000.0 / (0.52 * f64::from(line_size))) as usize;
    let lines: Vec<String> = wrap(c.tagline, chars).iter().map(|l| xml(l)).collect();
    let mut env = Environment::new();
    env.set_undefined_behavior(minijinja::UndefinedBehavior::Strict);
    let err = |e: minijinja::Error| Error::new("card", format!("{e:#}"));
    env.add_template("card.svg", template).map_err(err)?;
    env.get_template("card.svg")
        .map_err(err)?
        .render(minijinja::context! {
            bg => c.background, accent => c.accent, fg => fg,
            eyebrow => xml(&c.family_title.to_uppercase()), name => xml(c.name), host => xml(c.host),
            title_size => title_size, title_y => 140 + title_size + 30,
            text_family => FAMILY, headline_family => FAMILY, logo => (),
            lines => lines, line_size => line_size, line_y => 140 + title_size + 30 + line_size + 40, line_step => line_size * 13 / 10,
        })
        .map_err(err)
}

/// Renders the card to PNG bytes. The sizes shrink until every text fits inside the card.
pub fn render(template: &str, fonts: &[Vec<u8>], c: &Card) -> Result<Vec<u8>, Error> {
    if fonts.is_empty() {
        return Err(Error::new(
            "card",
            "no font in platform/fonts: a card is never drawn with a system font".into(),
        ));
    }
    let opt = usvg::Options {
        font_family: FAMILY.into(),
        ..usvg::Options::default()
    };
    let fonts = resolver(fonts);
    let resolvers = usvg::Resolvers {
        font: &fonts,
        ..usvg::Resolvers::default()
    };
    for (title_size, line_size) in [(112, 48), (96, 44), (80, 40), (64, 36), (52, 32)] {
        let tree =
            usvg::Tree::from_str(&svg(template, c, title_size, line_size)?, &opt, &resolvers)
                .map_err(|e| Error::new("card", e.to_string()))?;
        let texts = tree
            .node_by_id("texts")
            .ok_or_else(|| Error::new("card", "the template has no group with id texts".into()))?;
        let fits = texts
            .abs_bounding_box()
            .is_some_and(|b| b.right() <= RIGHT_LIMIT && b.bottom() <= HEIGHT as f32);
        if fits {
            let mut pixmap = tiny_skia::Pixmap::new(WIDTH, HEIGHT)
                .ok_or_else(|| Error::new("card", "no pixmap".into()))?;
            resvg::render(
                &tree,
                tiny_skia::Transform::identity(),
                &mut pixmap.as_mut(),
            );
            return pixmap
                .encode_png()
                .map_err(|e| Error::new("card", e.to_string()));
        }
    }
    Err(Error::new(
        "card",
        format!(
            "the text of {} does not fit on the card even at the smallest size",
            c.name
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn root(p: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../platform")
            .join(p)
    }

    fn fonts() -> Vec<Vec<u8>> {
        [
            "fonts/LiberationSans-Regular.ttf",
            "fonts/LiberationSans-Bold.ttf",
        ]
        .iter()
        .map(|f| std::fs::read(root(f)).expect("font"))
        .collect()
    }

    fn card<'a>(name: &'a str, tagline: &'a str) -> Card<'a> {
        Card {
            name,
            family_title: "Harbor Nix",
            tagline,
            host: "nixdemo.example.org",
            accent: "#5FA8D3",
            background: "#0B1120",
        }
    }

    #[test]
    fn a_long_tagline_wraps_at_word_boundaries() {
        assert_eq!(wrap("one two three four", 9), ["one two", "three", "four"]);
        assert_eq!(wrap("extraordinarily", 5), ["extraordinarily"]);
        assert!(wrap("", 10).is_empty());
    }

    #[test]
    fn the_card_is_a_png_of_the_right_size_and_the_same_every_time() {
        let t = std::fs::read_to_string(root("card.svg")).expect("template");
        let a = render(
            &t,
            &fonts(),
            &card("nixdemo", "Bounded journals for small NixOS machines"),
        )
        .expect("card");
        let b = render(
            &t,
            &fonts(),
            &card("nixdemo", "Bounded journals for small NixOS machines"),
        )
        .expect("card");
        assert_eq!(a, b, "the same text must give the same bytes");
        assert_eq!(&a[..8], b"\x89PNG\r\n\x1a\n");
        let pm = tiny_skia::Pixmap::decode_png(&a).expect("decodes");
        assert_eq!((pm.width(), pm.height()), (WIDTH, HEIGHT));
        let other = render(
            &t,
            &fonts(),
            &card("nixother", "Bounded journals for small NixOS machines"),
        )
        .expect("card");
        assert_ne!(a, other, "another name is another picture");
    }

    #[test]
    fn markup_in_a_text_is_drawn_as_text_and_cannot_break_the_template() {
        let t = std::fs::read_to_string(root("card.svg")).expect("template");
        assert!(render(
            &t,
            &fonts(),
            &card("a<b>&\"c'", "x </text><script>alert(1)</script>")
        )
        .is_ok());
    }

    #[test]
    fn a_name_too_wide_for_any_size_is_refused_and_no_font_is_a_refusal() {
        let t = std::fs::read_to_string(root("card.svg")).expect("template");
        let wide = "W".repeat(60);
        assert_eq!(
            render(&t, &fonts(), &card(&wide, "x")).unwrap_err().rule,
            "card"
        );
        assert_eq!(render(&t, &[], &card("a", "b")).unwrap_err().rule, "card");
    }
}
