//! Colours the way eyes see them (OKLab), and what a picture asks of the colours around it.

use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Colour(pub [u8; 3]);

/// Written the way style sheets want it.
impl fmt::Display for Colour {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let [r, g, b] = self.0;
        write!(f, "#{r:02x}{g:02x}{b:02x}")
    }
}

impl Colour {
    /// Reads `#rrggbb`. Anything else does not compile where this is used for constants.
    pub const fn hex(text: &str) -> Self {
        const fn digit(byte: u8) -> u8 {
            match byte {
                b'0'..=b'9' => byte - b'0',
                b'a'..=b'f' => byte - b'a' + 10,
                _ => panic!("not a hexadecimal digit"),
            }
        }
        let text = text.as_bytes();
        assert!(text.len() == 7 && text[0] == b'#');
        Self([digit(text[1]) * 16 + digit(text[2]), digit(text[3]) * 16 + digit(text[4]), digit(text[5]) * 16 + digit(text[6])])
    }

    fn linear(self) -> [f64; 3] {
        self.0.map(|part| {
            let part = f64::from(part) / 255.0;
            if part <= 0.04045 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) }
        })
    }

    pub fn luminance(self) -> f64 {
        let [r, g, b] = self.linear();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// WCAG contrast ratio.
    pub fn contrast(self, other: Self) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// What browsers show when a share of `other` lies over this colour.
    pub fn mix(self, other: Self, share: f64) -> Self {
        let mut mixed = self;
        for (part, over) in mixed.0.iter_mut().zip(other.0) {
            *part = (f64::from(*part) * (1.0 - share) + f64::from(over) * share).round() as u8;
        }
        mixed
    }

    /// Lightness from 0 to 1, and how much of red over green and yellow over blue there is.
    pub fn lab(self) -> [f64; 3] {
        let [r, g, b] = self.linear();
        let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
        let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
        let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
        [
            0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
            1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
            0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
        ]
    }

    /// As colourful as asked for, or as a screen can be at this lightness.
    pub fn from_lab([light, a, b]: [f64; 3]) -> Self {
        let light = light.clamp(0.0, 1.0);
        let at = |share: f64| {
            let (a, b) = (a * share, b * share);
            let l = (light + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
            let m = (light - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
            let s = (light - 0.089_484_177_5 * a - 1.291_485_548_0 * b).powi(3);
            [
                4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
                -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
                -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701_0 * s,
            ]
        };
        let shown = |parts: &[f64; 3]| parts.iter().all(|part| (-0.000_5..=1.000_5).contains(part));
        let share = (0..=50).rev().map(|step| f64::from(step) / 50.0).find(|share| shown(&at(*share))).unwrap_or(0.0);
        Self(at(share).map(|part| {
            let part = part.clamp(0.0, 1.0);
            let part = if part <= 0.003_130_8 { part * 12.92 } else { 1.055 * part.powf(1.0 / 2.4) - 0.055 };
            (part * 255.0).round() as u8
        }))
    }
}

/// The light a picture is seen in. Pages do the same in CSS: `saturate()`, then `multiply`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub colour: Colour,
    /// How much of its own colour the picture keeps, from 0 to 1.
    pub vivid: f64,
}

impl Light {
    /// Everything looks the way it is.
    pub const PLAIN: Self = Self { colour: Colour([255; 3]), vivid: 1.0 };

    pub fn on(self, picture: Colour) -> Colour {
        let [r, g, b] = picture.0.map(f64::from);
        let grey = 0.213 * r + 0.715 * g + 0.072 * b;
        let mut seen = picture;
        for (part, light) in seen.0.iter_mut().zip(self.colour.0) {
            let calmer = (grey + (f64::from(*part) - grey) * self.vivid).round();
            *part = (calmer * f64::from(light) / 255.0).round() as u8;
        }
        seen
    }
}

/// The same place on the wheel, `strength` away from grey.
pub fn towards(hue: f64, strength: f64) -> [f64; 2] {
    let (sin, cos) = hue.to_radians().sin_cos();
    [strength * cos, strength * sin]
}

/// What there is to see in a picture, as far as the colours around it need to know.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tone {
    /// Average lightness, from 0 to 1.
    pub light: f64,
    /// The colour there is most of: where it is on the wheel, in degrees, and how strong it is.
    pub hue: f64,
    pub chroma: f64,
    /// A second colour that is clearly another one, or the first again.
    pub other: f64,
    /// The extremes that text can meet, without single specks.
    pub darkest: Colour,
    pub brightest: Colour,
    /// How much spots next to each other differ in lightness: hardly in a clear sky, 0.04 in most
    /// photos, 0.09 in gravel.
    pub rough: f64,
}

/// How many parts the wheel of colours is divided into.
const PARTS: usize = 36;

impl Tone {
    /// Looks at a small version of the picture, `width` pixels wide; a pixel of it should be about
    /// as large as a letter.
    pub fn of(pixels: &[Colour], width: usize) -> Self {
        if pixels.is_empty() {
            return Self::default();
        }
        let count = pixels.len() as f64;
        let seen: Vec<([f64; 3], f64, usize)> = pixels
            .iter()
            .map(|pixel| {
                let lab = pixel.lab();
                let hue = lab[2].atan2(lab[1]).to_degrees().rem_euclid(360.0);
                (lab, lab[1].hypot(lab[2]), (hue / 360.0 * PARTS as f64) as usize % PARTS)
            })
            .collect();
        // Colour counts by how strong it is; nearly black and nearly white hardly have any.
        let mut wheel = [0.0; PARTS];
        for (lab, chroma, part) in &seen {
            wheel[*part] += chroma * (1.0 - (2.0 * lab[0] - 1.0).powi(4));
        }
        let light = |at: usize| seen[at].0[0];
        let steps = (0..seen.len()).flat_map(|at| {
            let (right, below) = ((at + 1) % width != 0, at + width < seen.len());
            [right.then(|| light(at + 1)), below.then(|| light(at + width))].into_iter().flatten().map(move |next| (next - light(at)).abs())
        });
        let (sum, many) = steps.fold((0.0, 0.0), |(sum, many), step| (sum + step, many + 1.0));
        let near = |a: usize, b: usize| a.abs_diff(b).min(PARTS - a.abs_diff(b));
        let around = |part: usize| (0..PARTS).map(|other| wheel[other] * (3.0 - near(part, other) as f64).max(0.0)).sum::<f64>();
        let most = |allowed: &dyn Fn(usize) -> bool| {
            (0..PARTS).filter(|part| allowed(*part)).max_by(|a, b| around(*a).total_cmp(&around(*b))).unwrap_or(0)
        };
        let first = most(&|_| true);
        let second = most(&|part| near(part, first) > 4);
        let second = if around(second) > 0.28 * around(first) { second } else { first };
        // The average of a colour's surroundings: its hue, and how strong it is where it is.
        let average = |part: usize| {
            let mut sum = [0.0; 3];
            for (lab, chroma, _) in seen.iter().filter(|(.., other)| near(part, *other) <= 2) {
                sum = [sum[0] + lab[1] * chroma, sum[1] + lab[2] * chroma, sum[2] + chroma];
            }
            let [a, b] = [sum[0], sum[1]].map(|part| part / sum[2].max(1e-9));
            (b.atan2(a).to_degrees().rem_euclid(360.0), a.hypot(b))
        };
        let (hue, strength) = average(first);
        // A red umbrella in a grey street does not make the street red.
        let overall = seen.iter().map(|(_, chroma, _)| chroma).sum::<f64>() / count;
        let mut sorted: Vec<Colour> = pixels.to_vec();
        sorted.sort_by(|a, b| a.luminance().total_cmp(&b.luminance()));
        let few = (sorted.len() / 200).max(1);
        let mean = |part: &[Colour]| {
            Colour([0, 1, 2].map(|at| (part.iter().map(|c| f64::from(c.0[at])).sum::<f64>() / part.len() as f64).round() as u8))
        };
        Self {
            light: seen.iter().map(|(lab, ..)| lab[0]).sum::<f64>() / count,
            hue,
            chroma: strength.min(2.2 * overall),
            other: average(second).0,
            darkest: mean(&sorted[..few]),
            brightest: mean(&sorted[sorted.len() - few..]),
            rough: sum / f64::max(many, 1.0),
        }
    }

    /// Whether light text belongs next to it.
    pub fn is_dark(&self) -> bool {
        self.light < 0.56
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_survive_the_way_there_and_back() {
        for text in ["#000000", "#ffffff", "#a3c4df", "#30264a", "#ff0000", "#00ff00", "#0000ff", "#808080"] {
            let colour = Colour::hex(text);
            assert_eq!(colour.to_string(), text);
            let back = Colour::from_lab(colour.lab());
            assert!(back.0.iter().zip(colour.0).all(|(a, b)| a.abs_diff(b) <= 1), "{text} became {back}");
        }
        assert!((Colour::hex("#ffffff").contrast(Colour::hex("#000000")) - 21.0).abs() < 1e-9);
        assert_eq!(Colour::hex("#000000").mix(Colour::hex("#ffffff"), 0.2).to_string(), "#333333");
    }

    #[test]
    fn impossible_colours_become_the_nearest_possible_ones() {
        let [a, b] = towards(150.0, 0.5);
        let green = Colour::from_lab([0.9, a, b]);
        let [light, a, b] = green.lab();
        assert!((light - 0.9).abs() < 0.01 && (b.atan2(a).to_degrees() - 150.0).abs() < 3.0, "{green}");
    }

    #[test]
    fn light_falls_on_colours() {
        let yellow = Colour::hex("#ffe080");
        assert_eq!(Light::PLAIN.on(yellow), yellow);
        let night = Light { colour: Colour::hex("#8080c0"), vivid: 0.0 };
        assert_eq!(night.on(Colour::hex("#ffffff")).to_string(), "#8080c0");
        let [r, g, b] = night.on(yellow).0;
        assert!(r == g && b > r, "without its own colour a thing has the colour of the light: {r} {g} {b}");
    }

    fn picture(parts: &[(&str, usize)]) -> Tone {
        Tone::of(&parts.iter().flat_map(|(colour, count)| vec![Colour::hex(colour); *count]).collect::<Vec<_>>(), 10)
    }

    #[test]
    fn knows_calm_from_rough() {
        let (black, white) = (Colour::hex("#000000"), Colour::hex("#ffffff"));
        let board = |square: usize| {
            let field = |at: usize| if (at % 20 / square + at / 20 / square).is_multiple_of(2) { black } else { white };
            (0..400).map(field).collect::<Vec<_>>()
        };
        assert_eq!(Tone::of(&[white; 400], 20).rough, 0.0);
        let (large, small) = (Tone::of(&board(10), 20).rough, Tone::of(&board(1), 20).rough);
        assert!(large < 0.06 && (small - 1.0).abs() < 0.01, "{large} {small}");
    }

    #[test]
    fn finds_what_a_picture_is_made_of() {
        let hue = |colour: &str| {
            let [_, a, b] = Colour::hex(colour).lab();
            b.atan2(a).to_degrees().rem_euclid(360.0)
        };
        let sunset = picture(&[("#f08a4b", 500), ("#6a3fa0", 300), ("#101018", 200)]);
        assert!((sunset.hue - hue("#f08a4b")).abs() < 12.0 && (sunset.other - hue("#6a3fa0")).abs() < 12.0, "{sunset:?}");
        assert_eq!(sunset.darkest, Colour::hex("#101018"));
        let sea = picture(&[("#2f7fd0", 700), ("#ffffff", 300)]);
        assert!((sea.hue - hue("#2f7fd0")).abs() < 6.0 && sea.other == sea.hue && !sea.is_dark(), "{sea:?}");
        let street = picture(&[("#7a7a7a", 990), ("#e01010", 10)]);
        assert!(street.chroma < 0.02, "{street:?}");
        assert!(picture(&[("#0b1020", 900), ("#ffe9a0", 100)]).is_dark());
        assert_eq!(Tone::of(&[], 96), Tone::default());
    }
}
