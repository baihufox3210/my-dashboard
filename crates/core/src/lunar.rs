//! The Chinese lunisolar calendar, worked out from new moons and the sun's longitude
//! instead of a table, so it does not run out.

use crate::astro::{julian_day, sun_longitude};
use crate::time::{DAY, civil_from_days, day_start, local_day};

const SYNODIC: f64 = 29.530_588_861;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LunarDate {
    pub month: u32,
    pub day: u32,
    pub leap: bool,
    /// Whether this month has 30 days (大月).
    pub long: bool,
}

impl LunarDate {
    pub fn label(self) -> String {
        const MONTHS: [&str; 12] = ["正", "二", "三", "四", "五", "六", "七", "八", "九", "十", "十一", "十二"];
        const DIGITS: [&str; 10] = ["十", "一", "二", "三", "四", "五", "六", "七", "八", "九"];
        let day = match self.day {
            1..=10 => format!("初{}", DIGITS[self.day as usize % 10]),
            11..=19 => format!("十{}", DIGITS[self.day as usize - 10]),
            20 => "二十".into(),
            21..=29 => format!("廿{}", DIGITS[self.day as usize - 20]),
            _ => "三十".into(),
        };
        format!("{}{}月{day}", if self.leap { "閏" } else { "" }, MONTHS[self.month as usize - 1])
    }

    pub fn festival(self) -> Option<&'static str> {
        if self.leap {
            return None;
        }
        Some(match (self.month, self.day) {
            (1, 1) => "春節",
            (1, 15) => "元宵節",
            (5, 5) => "端午節",
            (7, 7) => "七夕",
            (7, 15) => "中元節",
            (8, 15) => "中秋節",
            (9, 9) => "重陽節",
            (12, 29) if !self.long => "除夕",
            (12, 30) => "除夕",
            _ => return None,
        })
    }
}

/// Instant of the new moon number `k`, where 0 is the first one of 2000 (Meeus, chapter 49).
fn new_moon(k: f64) -> f64 {
    let t = k / 1236.85;
    let e = 1.0 - 0.002_516 * t - 0.000_007_4 * t * t;
    let sun = (2.5534 + 29.105_356_70 * k - 0.000_001_4 * t * t).to_radians();
    let moon = (201.5643 + 385.816_935_28 * k + 0.010_758_2 * t * t).to_radians();
    let f = (160.7108 + 390.670_502_84 * k - 0.001_611_8 * t * t).to_radians();
    let node = (124.7746 - 1.563_755_88 * k + 0.002_067_2 * t * t).to_radians();
    let main = [
        (-0.40720, moon),
        (0.17241 * e, sun),
        (0.01608, 2.0 * moon),
        (0.01039, 2.0 * f),
        (0.00739 * e, moon - sun),
        (-0.00514 * e, moon + sun),
        (0.00208 * e * e, 2.0 * sun),
        (-0.00111, moon - 2.0 * f),
        (-0.00057, moon + 2.0 * f),
        (0.00056 * e, 2.0 * moon + sun),
        (-0.00042, 3.0 * moon),
        (0.00042 * e, sun + 2.0 * f),
        (0.00038 * e, sun - 2.0 * f),
        (-0.00024 * e, 2.0 * moon - sun),
        (-0.00017, node),
        (-0.00007, moon + 2.0 * sun),
        (0.00004, 2.0 * moon - 2.0 * f),
        (0.00004, 3.0 * sun),
        (0.00003, moon + sun - 2.0 * f),
        (0.00003, 2.0 * moon + 2.0 * f),
        (-0.00003, moon + sun + 2.0 * f),
        (0.00003, moon - sun + 2.0 * f),
        (-0.00002, moon - sun - 2.0 * f),
        (-0.00002, 3.0 * moon + sun),
        (0.00002, 4.0 * moon),
    ];
    let planets = [
        (0.000325, 299.77 + 0.107408 * k - 0.009173 * t * t),
        (0.000165, 251.88 + 0.016321 * k),
        (0.000164, 251.83 + 26.651886 * k),
        (0.000126, 349.42 + 36.412478 * k),
        (0.000110, 84.66 + 18.206239 * k),
        (0.000062, 141.74 + 53.303771 * k),
        (0.000060, 207.14 + 2.453732 * k),
        (0.000056, 154.84 + 7.306860 * k),
        (0.000047, 34.52 + 27.261239 * k),
        (0.000042, 207.19 + 0.121824 * k),
        (0.000040, 291.34 + 1.844379 * k),
        (0.000037, 161.72 + 24.198154 * k),
        (0.000035, 239.56 + 25.513099 * k),
        (0.000023, 331.55 + 3.592518 * k),
    ];
    let mean = 2_451_550.097_66 + SYNODIC * k + 0.000_154_37 * t * t - 0.000_000_15 * t * t * t;
    let correction: f64 = main.iter().map(|(size, angle)| size * angle.sin()).sum::<f64>()
        + planets.iter().map(|(size, degrees)| size * degrees.to_radians().sin()).sum::<f64>();
    mean + correction - delta_t(t)
}

/// Difference between uniform time and clock time, in days (Espenak & Meeus, 2005 to 2050).
fn delta_t(centuries: f64) -> f64 {
    let years = centuries * 100.0;
    (62.92 + 0.32217 * years + 0.005589 * years * years) / 86_400.0
}

fn new_moon_day(k: i64) -> i64 {
    local_day(((new_moon(k as f64) - 2_440_587.5) * DAY as f64) as i64)
}

/// Number of the last new moon that falls on `day` or earlier.
fn month_at(day: i64) -> i64 {
    let mut k = ((julian_day(day_start(day)) - 2_451_550.1) / SYNODIC).floor() as i64 + 1;
    while new_moon_day(k) > day {
        k -= 1;
    }
    k
}

/// Which twelfth of the year the sun is in when `day` begins; it changes at each major solar term.
fn sector(day: i64) -> i64 {
    (sun_longitude(julian_day(day_start(day))) / 30.0).floor() as i64
}

/// The day the sun passes 270°, on or before `day`.
fn winter_solstice(day: i64) -> i64 {
    let (year, ..) = civil_from_days(day);
    let find = |year| {
        let mut candidate = crate::time::days_from_civil(year, 12, 18);
        while sector(candidate + 1) != 9 {
            candidate += 1;
        }
        candidate
    };
    let this_year = find(year);
    if this_year <= day { this_year } else { find(year - 1) }
}

/// A month without a major solar term is the leap month of a thirteen-month year.
fn lacks_major_term(k: i64) -> bool {
    sector(new_moon_day(k)) == sector(new_moon_day(k + 1))
}

pub fn lunar_date(ms: i64) -> LunarDate {
    let day = local_day(ms);
    let solstice = winter_solstice(day);
    // The solstice always falls in the eleventh month.
    let eleventh = month_at(solstice);
    let next_eleventh = month_at(winter_solstice(solstice + 370));
    let current = month_at(day);
    let leap_month = (next_eleventh - eleventh == 13).then(|| (eleventh + 1..next_eleventh).find(|k| lacks_major_term(*k))).flatten();
    let passed = current - eleventh - i64::from(leap_month.is_some_and(|leap| current >= leap));
    let first = new_moon_day(current);
    LunarDate {
        month: (passed + 10).rem_euclid(12) as u32 + 1,
        day: (day - first + 1) as u32,
        leap: leap_month == Some(current),
        long: new_moon_day(current + 1) - first == 30,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::{parse_day_key, parse_iso};

    #[test]
    fn labels() {
        let label = |text| lunar_date(parse_iso(text).unwrap()).label();
        assert_eq!(label("2026-12-22T12:00:00+08:00"), "十一月十四");
        assert_eq!(label("2026-02-17T00:00:00+08:00"), "正月初一");
        assert_eq!(label("2025-07-25T09:00:00+08:00"), "閏六月初一");
        assert_eq!(lunar_date(parse_iso("2026-09-25T09:00:00+08:00").unwrap()).festival(), Some("中秋節"));
        assert_eq!(lunar_date(parse_iso("2026-02-16T09:00:00+08:00").unwrap()).festival(), Some("除夕"));
    }

    /// First day of every lunar month from 2020 to 2060, printed by ICU's Chinese calendar. Two rows
    /// are corrected: ICU is a day off for the new years of 2027 and 2030, whose new moons are
    /// at 23:56 and 00:07.
    #[test]
    fn agrees_with_icu() {
        let table = include_str!("../tests/lunar-months.txt");
        let mut checked = 0;
        for line in table.lines() {
            let (date, month) = line.split_once(' ').unwrap();
            let (month, leap) = month.strip_suffix('L').map_or((month, false), |month| (month, true));
            let day = parse_day_key(date).unwrap();
            let found = lunar_date(day_start(day) + DAY / 2);
            assert_eq!((found.month, found.day, found.leap), (month.parse().unwrap(), 1, leap), "{date}");
            let before = lunar_date(day_start(day) - 1);
            assert!(before.day >= 29, "{date}: the day before is {before:?}");
            checked += 1;
        }
        assert!(checked > 500);
    }
}
