//! The page is the sky over Xinzhuang, from the horizon on the left to high up on the right:
//! three flat planes of colour, in four schemes picked by the height of the sun.

use crate::astro::{illumination, moon_phase, sun_altitude};
use crate::colour::{Colour, Light, Tone, towards};
use crate::lunar::lunar_date;
use crate::time::{MINUTE, clock_label, taipei};

pub const LATITUDE: f64 = 25.04;
pub const LONGITUDE: f64 = 121.45;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sky {
    Dawn,
    Day,
    Dusk,
    Night,
}

/// `ink` is text and solid buttons, `soft` is secondary text; both sit directly on the planes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    /// High up, the plane on the right.
    pub deep: Colour,
    pub sky: Colour,
    /// Near the horizon, the plane on the left.
    pub pale: Colour,
    pub ink: Colour,
    pub soft: Colour,
    pub dark: bool,
}

/// The least contrast of `ink` and of `soft` with whatever is behind them.
pub const READABLE: (f64, f64) = (7.0, 4.5);
/// In front of a picture they get more, so that some of it can show through the planes.
const WITH_ROOM: (f64, f64) = (9.0, 6.2);
/// More of a picture than this never shows behind text, in percent: of a calm one and of a rough
/// one, which would make lines hard to follow.
const MOST_THROUGH: (f64, f64) = (26.0, 14.0);

impl Sky {
    pub const ALL: [Self; 4] = [Self::Dawn, Self::Day, Self::Dusk, Self::Night];

    pub fn at(ms: i64) -> Self {
        let altitude = sun_altitude(ms, LATITUDE, LONGITUDE);
        match altitude {
            a if a > 6.0 => Self::Day,
            a if a < -6.0 => Self::Night,
            _ if taipei(ms).hour < 12 => Self::Dawn,
            _ => Self::Dusk,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Dawn => "dawn",
            Self::Day => "day",
            Self::Dusk => "dusk",
            Self::Night => "night",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|sky| sky.key() == key)
    }

    pub const fn palette(self) -> Palette {
        const fn of([deep, sky, pale, ink, soft]: [&str; 5], dark: bool) -> Palette {
            Palette {
                deep: Colour::hex(deep),
                sky: Colour::hex(sky),
                pale: Colour::hex(pale),
                ink: Colour::hex(ink),
                soft: Colour::hex(soft),
                dark,
            }
        }
        match self {
            Self::Dawn => of(["#dcc0c8", "#ecd6d1", "#f6e6da", "#33203a", "#664a62"], false),
            Self::Day => of(["#a3c4df", "#bcd6e9", "#d5e6f1", "#0d2137", "#34506a"], false),
            Self::Dusk => of(["#30264a", "#432f50", "#5a3a55", "#f6dfd0", "#cbb0b6"], true),
            Self::Night => of(["#0e1630", "#141d3a", "#1d294e", "#dfe6f4", "#9caac8"], true),
        }
    }

    /// The same sky in the colours of a picture: as light as it is, with the hues found in there.
    /// At dawn and at dusk a second colour of the picture stands at the horizon. The less colour a
    /// picture has, the more of the sky's own remains, only calmer.
    pub fn tinted(self, tone: &Tone) -> Palette {
        let plain = self.palette();
        let share = (tone.chroma / 0.1).clamp(0.0, 1.0);
        let share = share * share * (3.0 - 2.0 * share);
        let tint = |colour: Colour, hue: f64| {
            let [light, a, b] = colour.lab();
            let [found_a, found_b] = towards(hue, a.hypot(b) * 1.3);
            let own = 0.45 * (1.0 - share);
            [light, own * a + share * found_a, own * b + share * found_b]
        };
        let horizon = if matches!(self, Self::Dawn | Self::Dusk) { tone.other } else { tone.hue };
        let (deep, pale) = (tint(plain.deep, tone.hue), tint(plain.pale, horizon));
        let middle = [plain.sky.lab()[0], (deep[1] + pale[1]) / 2.0, (deep[2] + pale[2]) / 2.0];
        let [deep, sky, pale] = [deep, middle, pale].map(Colour::from_lab);
        let [ink, soft] = [plain.ink, plain.soft].map(|colour| Colour::from_lab(tint(colour, tone.hue)));
        Palette { deep, sky, pale, ink, soft, dark: plain.dark }.with_room()
    }

    /// The light a picture is seen in under this sky. A bright one would glare at night, so it is
    /// darkened and takes on the colour of the sky, the way films are shot at noon to look like
    /// midnight.
    pub fn light(self, tone: &Tone, palette: &Palette) -> Light {
        let (fitting, strength, vivid) = match self {
            Self::Dawn | Self::Day => return Light::PLAIN,
            Self::Dusk => (0.56, 0.07, 0.7),
            Self::Night => (0.44, 0.09, 0.4),
        };
        let wanted = (fitting / tone.light.max(0.01)).clamp(0.45, 1.0);
        let changed = ((1.0 - wanted) / 0.4).min(1.0);
        let [_, a, b] = palette.pale.lab();
        let [a, b] = towards(b.atan2(a).to_degrees(), strength * changed);
        Light { colour: Colour::from_lab([wanted, a, b]), vivid: 1.0 - (1.0 - vivid) * changed }
    }
}

impl Palette {
    /// The same planes with text that stands out more, so that a picture can show through them.
    pub fn with_room(self) -> Self {
        let away = |colour: Colour, enough: f64| {
            let mut lab = colour.lab();
            loop {
                let shown = Colour::from_lab(lab);
                if !(0.0..=1.0).contains(&lab[0]) || [self.deep, self.sky, self.pale].iter().all(|plane| shown.contrast(*plane) >= enough) {
                    return shown;
                }
                lab[0] += if self.dark { 0.004 } else { -0.004 };
            }
        };
        Self { ink: away(self.ink, WITH_ROOM.0), soft: away(self.soft, WITH_ROOM.1), ..self }
    }

    /// How much of a picture can show through a plane while the text on it stays readable, from 0
    /// to 1.
    pub fn through(&self, plane: Colour, tone: &Tone, light: Light) -> f64 {
        let worst = light.on(if self.dark { tone.brightest } else { tone.darkest });
        let readable = |percent: &u32| {
            let behind = plane.mix(worst, f64::from(*percent) / 100.0);
            // A little more, because browsers round the colours they mix.
            self.ink.contrast(behind) >= READABLE.0 + 0.1 && self.soft.contrast(behind) >= READABLE.1 + 0.1
        };
        let rough = ((tone.rough - 0.02) / 0.05).clamp(0.0, 1.0);
        let most = MOST_THROUGH.0 + (MOST_THROUGH.1 - MOST_THROUGH.0) * rough;
        f64::from((0..=most.round() as u32).rev().find(readable).unwrap_or(0)) / 100.0
    }
}

/// When the sky next changes, to the minute. Always within a day.
pub fn next_change(ms: i64) -> i64 {
    let now = Sky::at(ms);
    let mut at = ms - ms.rem_euclid(MINUTE) + MINUTE;
    while Sky::at(at) == now {
        at += MINUTE;
    }
    at
}

/// What the sky over the owner's town looks like right now, in one sentence.
pub fn tonight(now: i64) -> String {
    let lunar = lunar_date(now);
    let lit = (illumination(moon_phase(now)) * 100.0).round();
    let festival = lunar.festival().map(|name| format!("今天是{name}，")).unwrap_or_default();
    format!("新莊現在是{}，農曆{}，{festival}月亮亮了 {lit:.0}%。", clock_label(now), lunar.label())
}

/// The day in the calendar that follows the moon, and the festival it is.
pub fn moon_day(now: i64) -> String {
    let lunar = lunar_date(now);
    let festival = lunar.festival().map(|name| format!("，{name}")).unwrap_or_default();
    format!("農曆{}{festival}", lunar.label())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::{HOUR, parse_iso};

    #[test]
    fn every_scheme_is_readable() {
        for sky in Sky::ALL {
            let p = sky.palette();
            for plane in [p.deep, p.sky, p.pale] {
                assert!(p.ink.contrast(plane) >= READABLE.0, "{sky:?} ink on {plane} {:.2}", p.ink.contrast(plane));
                assert!(p.soft.contrast(plane) >= READABLE.1, "{sky:?} soft on {plane} {:.2}", p.soft.contrast(plane));
            }
        }
    }

    /// Whatever picture someone chooses, the text stays readable, also where the picture shows.
    #[test]
    fn every_picture_makes_readable_schemes() {
        let (black, white) = (Colour::hex("#000000"), Colour::hex("#ffffff"));
        for hue in (0..360).step_by(15) {
            for other in [hue, hue + 90, hue + 180] {
                for chroma in [0.0, 0.05, 0.12, 0.3] {
                    for (light, darkest, brightest) in [(0.2, black, white), (0.6, black, white), (0.95, Colour::hex("#b0b0b0"), white)] {
                        let tone = Tone { light, hue: hue.into(), chroma, other: f64::from(other % 360), darkest, brightest, rough: 0.0 };
                        for sky in Sky::ALL {
                            let p = sky.tinted(&tone);
                            let light = sky.light(&tone, &p);
                            assert_eq!(p.dark, sky.palette().dark);
                            for plane in [p.deep, p.sky, p.pale] {
                                let through = p.through(plane, &tone, light);
                                assert!(through >= 0.06, "{sky:?} {tone:?} shows only {through}");
                                for behind in [plane, plane.mix(light.on(darkest), through), plane.mix(light.on(brightest), through)] {
                                    assert!(p.ink.contrast(behind) >= READABLE.0, "{sky:?} {tone:?} ink on {behind}");
                                    assert!(p.soft.contrast(behind) >= READABLE.1, "{sky:?} {tone:?} soft on {behind}");
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn less_shows_of_a_rough_picture() {
        let through = |rough: f64| {
            let tone = Tone { light: 0.7, darkest: Colour::hex("#8090a0"), brightest: Colour::hex("#c0d0e0"), rough, ..Tone::default() };
            let p = Sky::Day.tinted(&tone);
            p.through(p.sky, &tone, Light::PLAIN)
        };
        assert_eq!((through(0.01), through(0.09)), (0.26, 0.14));
        assert!((0.15..0.26).contains(&through(0.04)));
    }

    #[test]
    fn pictures_give_their_colour_if_they_have_one() {
        let hue = |colour: Colour| {
            let [_, a, b] = colour.lab();
            b.atan2(a).to_degrees().rem_euclid(360.0)
        };
        let night = |chroma: f64| Sky::Night.tinted(&Tone { light: 0.6, hue: 150.0, other: 150.0, chroma, ..Tone::default() }).pale;
        assert!((hue(night(0.15)) - 150.0).abs() < 8.0, "a green forest makes the night green");
        assert!((hue(night(0.0)) - hue(Sky::Night.palette().pale)).abs() < 8.0, "in grey fog it stays blue");
    }

    #[test]
    fn bright_pictures_get_dark_at_night() {
        let light = |sky: Sky, light: f64| {
            let tone = Tone { light, chroma: 0.1, hue: 250.0, ..Tone::default() };
            sky.light(&tone, &sky.tinted(&tone))
        };
        assert_eq!(light(Sky::Day, 0.85), Light::PLAIN);
        let (dusk, night) = (light(Sky::Dusk, 0.85), light(Sky::Night, 0.85));
        assert!(night.colour.luminance() < dusk.colour.luminance() && dusk.colour.luminance() < 0.4);
        assert!(night.vivid < dusk.vivid && dusk.vivid < 1.0);
        let [red, _, blue] = night.colour.0;
        assert!(blue > red, "moonlight on a blue picture is blue");
        assert_eq!(light(Sky::Night, 0.25), Light::PLAIN, "a dark picture is dark enough");
    }

    #[test]
    fn follows_the_sun() {
        let at = |text| Sky::at(parse_iso(text).unwrap());
        assert_eq!(at("2026-12-22T06:40:00+08:00"), Sky::Dawn);
        assert_eq!(at("2026-12-22T12:00:00+08:00"), Sky::Day);
        assert_eq!(at("2026-12-22T17:10:00+08:00"), Sky::Dusk);
        assert_eq!(at("2026-12-22T22:41:00+08:00"), Sky::Night);
        assert_eq!(at("2026-06-21T18:00:00+08:00"), Sky::Day);
    }

    #[test]
    fn changes_four_times_a_day() {
        let mut now = parse_iso("2026-12-22T00:00:00+08:00").unwrap();
        let mut seen = vec![];
        for _ in 0..4 {
            now = next_change(now);
            seen.push(Sky::at(now));
        }
        assert_eq!(seen, [Sky::Dawn, Sky::Day, Sky::Dusk, Sky::Night]);
        assert!(now - parse_iso("2026-12-22T00:00:00+08:00").unwrap() < 24 * HOUR);
    }
}
