//! The page is the sky over Xinzhuang, from the horizon on the left to high up on the right:
//! three flat planes of colour, in four schemes picked by the height of the sun.

use crate::astro::{illumination, moon_phase, sun_altitude};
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
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    /// High up, the plane on the right.
    pub deep: &'static str,
    pub sky: &'static str,
    /// Near the horizon, the plane on the left.
    pub pale: &'static str,
    pub ink: &'static str,
    pub soft: &'static str,
    pub dark: bool,
}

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

    pub fn palette(self) -> Palette {
        match self {
            Self::Dawn => Palette { deep: "#dcc0c8", sky: "#ecd6d1", pale: "#f6e6da", ink: "#33203a", soft: "#664a62", dark: false },
            Self::Day => Palette { deep: "#a3c4df", sky: "#bcd6e9", pale: "#d5e6f1", ink: "#0d2137", soft: "#34506a", dark: false },
            Self::Dusk => Palette { deep: "#30264a", sky: "#432f50", pale: "#5a3a55", ink: "#f6dfd0", soft: "#cbb0b6", dark: true },
            Self::Night => Palette { deep: "#0e1630", sky: "#141d3a", pale: "#1d294e", ink: "#dfe6f4", soft: "#9caac8", dark: true },
        }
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

fn channels(hex: &str) -> [f64; 3] {
    let value = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    [value >> 16, value >> 8, value].map(|part| f64::from(part & 0xff) / 255.0)
}

/// WCAG contrast ratio of two `#rrggbb` colours.
pub fn contrast(a: &str, b: &str) -> f64 {
    let luminance = |hex| {
        let [r, g, b] = channels(hex).map(|c| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (a, b): (f64, f64) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Bytes of a colour, for drawing with it on the server.
pub fn rgb(hex: &str) -> [u8; 3] {
    channels(hex).map(|c| (c * 255.0).round() as u8)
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
                assert!(contrast(p.ink, plane) >= 7.0, "{sky:?} ink on {plane} {:.2}", contrast(p.ink, plane));
                assert!(contrast(p.soft, plane) >= 4.5, "{sky:?} soft on {plane} {:.2}", contrast(p.soft, plane));
            }
        }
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
