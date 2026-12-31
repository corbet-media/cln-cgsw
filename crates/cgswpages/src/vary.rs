//! Seeded variation: each page of a group gets its own colour and shapes inside the meta-design's
//! bounds, decided by its name alone, so it is stable across rebuilds and when pages are added.
//! The accent's lightness is solved until it reads at 4.5:1 in both modes, on the background and on
//! its own tint (the pale fill behind code spans and secondary buttons).

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::model::{Bounds, Shapes};
use crate::Error;

pub const MIN_CONTRAST: f64 = 4.5;

/// How much of the accent tints a surface (`--accent-dim`): the page's CSS uses this value and the
/// contrast solver reads text on exactly this tint.
pub const TINT: f64 = 0.12;

/// A number in [0, 1) from the group, the page and the dimension being varied.
pub fn unit(group: &str, page: &str, dimension: &str) -> f64 {
    let d = Sha256::digest(format!("{group}/{page}/{dimension}").as_bytes());
    let mut b = [0u8; 8];
    b.copy_from_slice(&d[..8]);
    u64::from_be_bytes(b) as f64 / 2f64.powi(64)
}

/// OKLCH to clamped sRGB (0..1 per channel).
pub fn oklch_to_srgb(l: f64, c: f64, h_deg: f64) -> [f64; 3] {
    let (a, b) = (c * h_deg.to_radians().cos(), c * h_deg.to_radians().sin());
    let l_ = l + 0.396_337_777_4 * a + 0.215_803_757_3 * b;
    let m_ = l - 0.105_561_345_8 * a - 0.063_854_172_8 * b;
    let s_ = l - 0.089_484_177_5 * a - 1.291_485_548_0 * b;
    let (l3, m3, s3) = (l_.powi(3), m_.powi(3), s_.powi(3));
    let lin = [
        4.076_741_662_1 * l3 - 3.307_711_591_3 * m3 + 0.230_969_929_2 * s3,
        -1.268_438_004_6 * l3 + 2.609_757_401_1 * m3 - 0.341_319_396_5 * s3,
        -0.004_196_086_3 * l3 - 0.703_418_614_7 * m3 + 1.707_614_701_0 * s3,
    ];
    let gamma = |x: f64| {
        let x = x.clamp(0.0, 1.0);
        if x <= 0.003_130_8 {
            12.92 * x
        } else {
            1.055 * x.powf(1.0 / 2.4) - 0.055
        }
    };
    [gamma(lin[0]), gamma(lin[1]), gamma(lin[2])]
}

pub fn hex(rgb: [f64; 3]) -> String {
    format!(
        "#{:02X}{:02X}{:02X}",
        (rgb[0] * 255.0).round() as u8,
        (rgb[1] * 255.0).round() as u8,
        (rgb[2] * 255.0).round() as u8
    )
}

pub fn parse_hex(h: &str) -> Option<[f64; 3]> {
    let h = h.strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let c = |i: usize| {
        u8::from_str_radix(&h[i..i + 2], 16)
            .ok()
            .map(|v| f64::from(v) / 255.0)
    };
    Some([c(0)?, c(2)?, c(4)?])
}

/// WCAG 2 relative luminance.
pub fn luminance(rgb: [f64; 3]) -> f64 {
    let f = |c: f64| {
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(rgb[0]) + 0.7152 * f(rgb[1]) + 0.0722 * f(rgb[2])
}

/// WCAG 2 contrast ratio.
pub fn contrast(a: [f64; 3], b: [f64; 3]) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// The surface an accent tints: the accent at [`TINT`] over the background.
pub fn tinted(accent: [f64; 3], background: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|i| background[i] * (1.0 - TINT) + accent[i] * TINT)
}

/// The readable accent for one hue and mode: in light mode the lightest that passes, in dark mode
/// the darkest that passes, so the accent stays as close to the middle as the contrast allows.
/// It must read on the background and on its own tint, as the 8-bit colour the page will carry.
pub fn solve(hue: f64, chroma: f64, background: [f64; 3], dark: bool) -> Option<([f64; 3], f64)> {
    let candidates: Box<dyn Iterator<Item = u32>> = if dark {
        Box::new(50..=97)
    } else {
        Box::new((15..=75).rev())
    };
    for l in candidates {
        let rgb = oklch_to_srgb(f64::from(l) / 100.0, chroma, hue);
        let rgb = parse_hex(&hex(rgb)).unwrap_or(rgb);
        let r = contrast(rgb, background).min(contrast(rgb, tinted(rgb, background)));
        if r >= MIN_CONTRAST {
            return Some((rgb, contrast(rgb, background)));
        }
    }
    None
}

/// The text colour on a coloured surface (an accent button, the card): whichever of near-black or
/// white reads better.
pub fn readable_on(surface: [f64; 3]) -> [f64; 3] {
    let (black, white) = ([0.043, 0.067, 0.125], [1.0, 1.0, 1.0]);
    if contrast(surface, black) >= contrast(surface, white) {
        black
    } else {
        white
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Variation {
    pub hue: f64,
    pub accent_light: String,
    pub contrast_light: f64,
    pub accent_dark: String,
    pub contrast_dark: f64,
    pub on_accent_light: String,
    pub on_accent_dark: String,
    pub radius: String,
    pub pattern: String,
}

fn backgrounds(shapes: &Shapes) -> Result<([f64; 3], [f64; 3]), Error> {
    let p = |h: &str| {
        parse_hex(h).ok_or_else(|| Error::new("look", format!("background {h} is not #rrggbb")))
    };
    Ok((p(&shapes.background.light)?, p(&shapes.background.dark)?))
}

/// Refuses bounds that could ever give an unreadable page: every hue of the range, sampled every
/// degree, must reach the contrast in both modes, and every shape must exist in the look.
pub fn check_bounds(b: &Bounds, shapes: &Shapes) -> Result<(), Error> {
    let (light, dark) = backgrounds(shapes)?;
    if b.hue[0] > b.hue[1] || b.chroma <= 0.0 || b.chroma > 0.37 {
        return Err(Error::new(
            "bounds",
            format!("hue {:?} or chroma {} out of range", b.hue, b.chroma),
        ));
    }
    let mut h = b.hue[0];
    while h <= b.hue[1] {
        if solve(h, b.chroma, light, false).is_none() || solve(h, b.chroma, dark, true).is_none() {
            return Err(Error::new(
                "contrast",
                format!(
                    "hue {h:.0} at chroma {} cannot reach {MIN_CONTRAST}:1",
                    b.chroma
                ),
            ));
        }
        h += 1.0;
    }
    for r in &b.radius {
        if !shapes.radius.contains_key(r) {
            return Err(Error::new(
                "bounds",
                format!("radius {r} is not in the look's shapes"),
            ));
        }
    }
    for p in &b.pattern {
        if !shapes.pattern.contains_key(p) {
            return Err(Error::new(
                "bounds",
                format!("pattern {p} is not in the look's shapes"),
            ));
        }
    }
    if b.radius.is_empty() || b.pattern.is_empty() {
        return Err(Error::new(
            "bounds",
            "radius and pattern need at least one value".into(),
        ));
    }
    if b.swap {
        return Err(Error::new(
            "bounds",
            "swapping sections is not built yet; set swap = false".into(),
        ));
    }
    Ok(())
}

/// The variation of one page.
pub fn vary(group: &str, page: &str, b: &Bounds, shapes: &Shapes) -> Result<Variation, Error> {
    let (light, dark) = backgrounds(shapes)?;
    let hue = b.hue[0] + unit(group, page, "hue") * (b.hue[1] - b.hue[0]);
    let pick = |set: &[String], dim: &str| {
        set[((unit(group, page, dim) * set.len() as f64) as usize).min(set.len() - 1)].clone()
    };
    let fail = || {
        Error::new(
            "contrast",
            format!("{page}: no readable lightness at hue {hue:.0}"),
        )
    };
    let (al, cl) = solve(hue, b.chroma, light, false).ok_or_else(fail)?;
    let (ad, cd) = solve(hue, b.chroma, dark, true).ok_or_else(fail)?;
    Ok(Variation {
        hue: (hue * 10.0).round() / 10.0,
        accent_light: hex(al),
        contrast_light: (cl * 100.0).round() / 100.0,
        accent_dark: hex(ad),
        contrast_dark: (cd * 100.0).round() / 100.0,
        on_accent_light: hex(readable_on(al)),
        on_accent_dark: hex(readable_on(ad)),
        radius: pick(&b.radius, "radius"),
        pattern: pick(&b.pattern, "pattern"),
    })
}

/// `#RRGGBB` as the translucent tint the page lays over a surface.
fn rgba(h: &str) -> String {
    let c = parse_hex(h)
        .unwrap_or([0.0; 3])
        .map(|x| (x * 255.0).round() as u8);
    format!("rgba({}, {}, {}, {TINT})", c[0], c[1], c[2])
}

/// The page's own stylesheet: custom properties only.
pub fn css(v: &Variation, shapes: &Shapes) -> String {
    let r = shapes.radius.get(&v.radius).cloned().unwrap_or_default();
    let p = shapes.pattern.get(&v.pattern).cloned().unwrap_or_default();
    format!(
        ":root {{ --accent: {al}; --accent-hover: {al}; --accent-dim: {tl}; --accent-text: {ol}; --radius: {r}; --pattern: {p}; }}\n\
         @media (prefers-color-scheme: dark) {{ :root {{ --accent: {ad}; --accent-hover: {ad}; --accent-dim: {td}; --accent-text: {od}; }} }}\n\
         :root[data-theme=\"dark\"] {{ --accent: {ad}; --accent-hover: {ad}; --accent-dim: {td}; --accent-text: {od}; }}\n\
         :root[data-theme=\"light\"] {{ --accent: {al}; --accent-hover: {al}; --accent-dim: {tl}; --accent-text: {ol}; }}\n",
        al = v.accent_light, ad = v.accent_dark, ol = v.on_accent_light, od = v.on_accent_dark, tl = rgba(&v.accent_light), td = rgba(&v.accent_dark)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn shapes() -> Shapes {
        Shapes {
            radius: BTreeMap::from([
                ("soft".into(), "10px".into()),
                ("round".into(), "18px".into()),
            ]),
            pattern: BTreeMap::from([("none".into(), "none".into()), ("dots".into(), "x".into())]),
            background: crate::model::Modes {
                light: "#FFFFFF".into(),
                dark: "#0B1120".into(),
            },
            forbid: vec![],
        }
    }

    fn bounds() -> Bounds {
        Bounds {
            hue: [215.0, 265.0],
            chroma: 0.12,
            radius: vec!["soft".into(), "round".into()],
            pattern: vec!["dots".into(), "none".into()],
            swap: false,
        }
    }

    #[test]
    fn a_page_gets_the_same_variation_on_every_build() {
        assert_eq!(
            vary("demopages", "nixdemo", &bounds(), &shapes()).ok(),
            vary("demopages", "nixdemo", &bounds(), &shapes()).ok()
        );
    }

    #[test]
    fn the_sketch_value_for_nixvps_is_reproduced() {
        let v = vary("nixpages", "nixvps", &bounds(), &shapes()).expect("varies");
        assert_eq!(v.hue.round(), 223.0);
    }

    #[test]
    fn every_accent_reads_at_four_and_a_half_to_one_in_both_modes() {
        for page in [
            "nixdemo",
            "nixother",
            "nixthird",
            "nixfourth",
            "a",
            "b",
            "c",
        ] {
            let v = vary("demopages", page, &bounds(), &shapes()).expect("varies");
            assert!(
                v.contrast_light >= MIN_CONTRAST && v.contrast_dark >= MIN_CONTRAST,
                "{page}: {v:?}"
            );
        }
    }

    #[test]
    fn every_accent_also_reads_on_its_own_tint() {
        let s = shapes();
        let (light, dark) = (
            parse_hex(&s.background.light).expect("hex"),
            parse_hex(&s.background.dark).expect("hex"),
        );
        for page in [
            "nixdemo",
            "nixother",
            "nixthird",
            "nixfourth",
            "a",
            "b",
            "c",
            "d",
            "e",
        ] {
            let v = vary("demopages", page, &bounds(), &s).expect("varies");
            for (accent, bg) in [(&v.accent_light, light), (&v.accent_dark, dark)] {
                let a = parse_hex(accent).expect("hex");
                assert!(
                    contrast(a, tinted(a, bg)) >= MIN_CONTRAST,
                    "{page}: {accent} on its tint"
                );
            }
        }
        assert!(css(
            &vary("demopages", "nixdemo", &bounds(), &s).expect("varies"),
            &s
        )
        .contains("--accent-dim: rgba("));
    }

    #[test]
    fn bounds_that_cannot_reach_the_contrast_are_refused() {
        let mut grey = shapes();
        grey.background.light = "#767676".into();
        assert_eq!(check_bounds(&bounds(), &grey).unwrap_err().rule, "contrast");
        assert!(check_bounds(&bounds(), &shapes()).is_ok());
    }

    #[test]
    fn a_shape_the_look_does_not_have_is_refused() {
        let b = Bounds {
            radius: vec!["pointy".into()],
            ..bounds()
        };
        assert_eq!(check_bounds(&b, &shapes()).unwrap_err().rule, "bounds");
    }
}
