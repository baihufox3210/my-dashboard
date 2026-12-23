//! A year on GitHub, drawn as a sky: every day is a star, and it is the brighter the more was done.

use crate::figures::Figures;
use baihu_core::time::civil_from_days;
use maud::{Html, html};

/// How far apart weeks and days are.
const WEEK: f64 = 10.0;
const DAY: f64 = 15.0;
/// How far a star may be from its place, as a part of that.
const STRAY: f64 = 0.62;

pub fn draw(figures: &Figures) -> String {
    let page = html! {
        @if !figures.numbers.is_empty() || !figures.days.is_empty() {
            div.card {
                @if !figures.numbers.is_empty() { dl.figures { @for (name, number) in &figures.numbers { div { dt { (name) } dd { (number) } } } } }
                @if !figures.days.is_empty() { (sky(figures)) }
            }
        }
        @if !figures.languages.is_empty() {
            div.card {
                dl.shares { @for (name, share) in &figures.languages { div style=(format!("--share:{:.3}", share / 100.0)) { dt { (name) } dd { (share) "%" } } } }
            }
        }
    };
    page.into_string()
}

/// Between -0.5 and 0.5, and always the same for the same day.
fn stray(day: i64, salt: i64) -> f64 {
    let mixed = (day * 31 + salt).wrapping_mul(0x9E37_79B9).rotate_left(17).wrapping_mul(0x85EB_CA6B);
    (mixed >> 20).rem_euclid(1_000) as f64 / 999.0 - 0.5
}

fn sky(figures: &Figures) -> Html {
    let first = figures.until - figures.days.len() as i64 + 1;
    // Weeks begin on a Sunday, and the first day of 1970 was a Thursday.
    let sunday = first - (first + 4).rem_euclid(7);
    let weeks = (figures.until - sunday) / 7 + 1;
    let width = weeks as f64 * WEEK;
    let mut stars = [const { String::new() }; 5];
    let mut months = Vec::new();
    for (day, busy) in (first..).zip(figures.days.bytes()) {
        let week = (day - sunday) / 7;
        let x = (week as f64 + 0.5 + STRAY * stray(day, 1)) * WEEK;
        let y = ((day - sunday - week * 7) as f64 + 0.5 + STRAY * stray(day, 2)) * DAY;
        if let Some(stars) = stars.get_mut(usize::from(busy.wrapping_sub(b'0'))) {
            stars.push_str(&format!("M{x:.1} {y:.1}h0"));
        }
        let (_, month, date) = civil_from_days(day);
        if date == 1 {
            months.push((month, (week as f64 + 0.5) * WEEK / width * 100.0));
        }
    }
    html! {
        div.year {
            svg viewBox=(format!("0 0 {width} {}", 7.0 * DAY)) role="img" aria-label="過去一年每天的貢獻" {
                @for (busy, stars) in stars.iter().enumerate().filter(|(_, stars)| !stars.is_empty()) { path data-busy=(busy) d=(stars) {} }
            }
            p aria-hidden="true" { @for (month, place) in months.iter().filter(|(_, place)| *place < 96.0) { span style=(format!("left:{place:.1}%")) { (month) " 月" } } }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_day_is_a_star() {
        // Friday, 25 December 2026, until Friday, 1 January 2027
        let figures = Figures { days: "01020040".into(), until: 20_819, ..Figures::default() };
        let page = draw(&figures);
        assert!(page.contains("viewBox=\"0 0 20 105\""), "{page}");
        let stars = |busy: u32| {
            page.split(&format!("data-busy=\"{busy}\" d=\""))
                .nth(1)
                .map_or(0, |path| path.split('"').next().unwrap_or("").matches('M').count())
        };
        assert_eq!([0, 1, 2, 3, 4].map(stars), [5, 1, 1, 0, 1]);
        assert!(page.contains("<span style=\"left:75.0%\">1 月</span>"), "{page}");
        assert_eq!(draw(&Figures::default()), "");
    }

    #[test]
    fn shows_numbers_and_languages() {
        let figures =
            Figures { numbers: vec![("Commits".into(), "889".into())], languages: vec![("C<".into(), 64.9)], ..Figures::default() };
        assert_eq!(
            draw(&figures),
            "<div class=\"card\"><dl class=\"figures\"><div><dt>Commits</dt><dd>889</dd></div></dl></div>\
             <div class=\"card\"><dl class=\"shares\"><div style=\"--share:0.649\"><dt>C&lt;</dt><dd>64.9%</dd></div></dl></div>"
        );
    }
}
