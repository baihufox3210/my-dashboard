//! Civil time in Taiwan (UTC+8, no daylight saving). Instants are milliseconds since the Unix epoch.

pub const MINUTE: i64 = 60_000;
pub const HOUR: i64 = 60 * MINUTE;
pub const DAY: i64 = 24 * HOUR;
const OFFSET: i64 = 8 * HOUR;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Civil {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    /// 0 is Sunday.
    pub weekday: u32,
}

/// Days since 1970-01-01 for a Gregorian date (Howard Hinnant's algorithm).
pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (i64::from(month) + if month > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// The Taiwanese calendar day an instant falls on, counted from 1970-01-01.
pub fn local_day(ms: i64) -> i64 {
    (ms + OFFSET).div_euclid(DAY)
}

/// The instant a Taiwanese calendar day starts.
pub fn day_start(day: i64) -> i64 {
    day * DAY - OFFSET
}

fn split(shifted: i64) -> Civil {
    let days = shifted.div_euclid(DAY);
    let rest = shifted.rem_euclid(DAY);
    let (year, month, day) = civil_from_days(days);
    Civil {
        year,
        month,
        day,
        hour: (rest / HOUR) as u32,
        minute: (rest / MINUTE % 60) as u32,
        second: (rest / 1000 % 60) as u32,
        weekday: (days + 4).rem_euclid(7) as u32,
    }
}

pub fn taipei(ms: i64) -> Civil {
    split(ms + OFFSET)
}

/// `2026-12-22` for a day number.
pub fn day_key(day: i64) -> String {
    let (y, m, d) = civil_from_days(day);
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn parse_day_key(key: &str) -> Option<i64> {
    let mut parts = key.splitn(3, '-');
    let year = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    ((1..=12).contains(&month) && (1..=31).contains(&day)).then(|| days_from_civil(year, month, day))
}

/// RFC 3339 / ISO 8601 in UTC, the format browsers print and the old JSON files used.
pub fn to_iso(ms: i64) -> String {
    let c = split(ms);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z", c.year, c.month, c.day, c.hour, c.minute, c.second, ms.rem_euclid(1000))
}

/// Accepts a date on its own, or a date and time with an optional fraction and offset.
pub fn parse_iso(text: &str) -> Option<i64> {
    let text = text.trim();
    let date = parse_day_key(text.get(..10)?)?;
    let Some(rest) = text.get(10..).filter(|rest| !rest.is_empty()) else { return Some(date * DAY) };
    let rest = rest.strip_prefix(['T', 't', ' '])?;
    let clock_end = rest.find(|c: char| !c.is_ascii_digit() && c != ':' && c != '.').unwrap_or(rest.len());
    let (clock, zone) = rest.split_at(clock_end);
    let mut fields = clock.split(':');
    let hour: i64 = fields.next()?.parse().ok()?;
    let minute: i64 = fields.next()?.parse().ok()?;
    let second: f64 = fields.next().map_or(Some(0.0), |value| value.parse().ok())?;
    let offset = match zone {
        "" | "Z" | "z" => 0,
        _ => {
            let sign = if zone.starts_with('-') { -1 } else { 1 };
            let digits: String = zone.chars().filter(char::is_ascii_digit).collect();
            let hours: i64 = digits.get(..2)?.parse().ok()?;
            let minutes: i64 = digits.get(2..4).map_or(Some(0), |value| value.parse().ok())?;
            sign * (hours * HOUR + minutes * MINUTE)
        }
    };
    (hour < 24 && minute < 60 && second < 61.0)
        .then(|| date * DAY + hour * HOUR + minute * MINUTE + (second * 1000.0).round() as i64 - offset)
}

/// The date format of RSS feeds and HTTP headers.
pub fn http_date(ms: i64) -> String {
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let c = split(ms);
    let (weekday, month) = (DAYS[c.weekday as usize], MONTHS[c.month as usize - 1]);
    format!("{weekday}, {:02} {month} {:04} {:02}:{:02}:{:02} GMT", c.day, c.year, c.hour, c.minute, c.second)
}

/// `11 月 15 日`, with the year in front unless it is this year.
pub fn date_label(ms: i64, now: i64) -> String {
    let c = taipei(ms);
    let label = format!("{} 月 {} 日", c.month, c.day);
    if c.year == taipei(now).year { label } else { format!("{} 年 {label}", c.year) }
}

pub fn full_date(ms: i64) -> String {
    let c = taipei(ms);
    format!("{} 年 {} 月 {} 日", c.year, c.month, c.day)
}

/// `晚上 10:41`
pub fn clock_label(ms: i64) -> String {
    let c = taipei(ms);
    let part = match c.hour {
        0..=4 => "凌晨",
        5..=11 => "早上",
        12 => "中午",
        13..=17 => "下午",
        _ => "晚上",
    };
    let hour = if c.hour.is_multiple_of(12) { 12 } else { c.hour % 12 };
    format!("{part} {hour}:{:02}", c.minute)
}

/// `3 天 4 小時`, never more than two parts.
pub fn duration(ms: i64) -> String {
    let (days, hours, minutes) = (ms / DAY, ms % DAY / HOUR, ms % HOUR / MINUTE);
    match (days, hours) {
        (0, 0) => format!("{} 分鐘", minutes.max(1)),
        (0, _) if minutes == 0 => format!("{hours} 小時"),
        (0, _) => format!("{hours} 小時 {minutes} 分鐘"),
        (_, 0) => format!("{days} 天"),
        _ => format!("{days} 天 {hours} 小時"),
    }
}

pub fn relative(ms: i64, now: i64) -> String {
    match now - ms {
        ago if ago < MINUTE => "剛剛".into(),
        ago if ago < HOUR => format!("{} 分鐘前", ago / MINUTE),
        ago if ago < DAY => format!("{} 小時前", ago / HOUR),
        ago if ago < 30 * DAY => format!("{} 天前", ago / DAY),
        _ => date_label(ms, now),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_are_short() {
        for (ms, expected) in [
            (0, "1 分鐘"),
            (59 * MINUTE, "59 分鐘"),
            (HOUR, "1 小時"),
            (4 * HOUR + 12 * MINUTE, "4 小時 12 分鐘"),
            (DAY + 5 * MINUTE, "1 天"),
            (3 * DAY + 4 * HOUR + 50 * MINUTE, "3 天 4 小時"),
        ] {
            assert_eq!(duration(ms), expected);
        }
    }

    #[test]
    fn dates_round_trip() {
        for day in (-200_000..200_000).step_by(37) {
            let (y, m, d) = civil_from_days(day);
            assert_eq!(days_from_civil(y, m, d), day);
        }
        assert_eq!(day_key(days_from_civil(2026, 12, 22)), "2026-12-22");
        assert_eq!(parse_day_key("2026-13-01"), None);
    }

    #[test]
    fn iso_strings_round_trip() {
        let ms = parse_iso("2026-09-22T00:00:00.000Z").unwrap();
        assert_eq!(to_iso(ms), "2026-09-22T00:00:00.000Z");
        assert_eq!(parse_iso("2026-09-22T08:00:00+08:00"), Some(ms));
        assert_eq!(parse_iso("2026-09-22"), Some(ms));
        assert_eq!(parse_iso("2026-09-22T00:00:00.123Z"), Some(ms + 123));
        for bad in ["", "yesterday", "2026-09-22T99:00:00Z", "2026-09-22X"] {
            assert_eq!(parse_iso(bad), None, "{bad}");
        }
    }

    #[test]
    fn labels_use_taiwan_time() {
        let ms = parse_iso("2026-12-22T14:41:05Z").unwrap();
        assert_eq!(clock_label(ms), "晚上 10:41");
        assert_eq!(date_label(ms, ms), "12 月 22 日");
        assert_eq!(date_label(ms, ms + 30 * DAY), "2026 年 12 月 22 日");
        assert_eq!(taipei(ms).weekday, 2);
        assert_eq!(http_date(ms), "Tue, 22 Dec 2026 14:41:05 GMT");
        assert_eq!(clock_label(parse_iso("2026-12-22T16:05:00Z").unwrap()), "凌晨 12:05");
        assert_eq!(clock_label(parse_iso("2026-12-22T04:05:00Z").unwrap()), "中午 12:05");
        // The day changes at midnight in Taiwan, which is 16:00 UTC.
        assert_eq!(day_key(local_day(parse_iso("2026-12-22T15:59:59Z").unwrap())), "2026-12-22");
        assert_eq!(day_key(local_day(parse_iso("2026-12-22T16:00:00Z").unwrap())), "2026-12-23");
    }

    #[test]
    fn relative_times() {
        let now = parse_iso("2026-12-22T14:41:05Z").unwrap();
        assert_eq!(relative(now - 5_000, now), "剛剛");
        assert_eq!(relative(now - 5 * MINUTE, now), "5 分鐘前");
        assert_eq!(relative(now - 5 * HOUR, now), "5 小時前");
        assert_eq!(relative(now - 5 * DAY, now), "5 天前");
        assert_eq!(relative(now - 50 * DAY, now), "11 月 2 日");
    }
}
