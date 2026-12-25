//! What falls, rises or flies over the pages on the holidays of Taiwan.

use baihu_core::lunar::lunar_date;
use baihu_core::time::{DAY, taipei};
use maud::{Html, html};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Season {
    Snow,
    Fireworks,
    Plum,
    Lanterns,
    Hearts,
    Bamboo,
    Meteors,
    Osmanthus,
    Bats,
}

/// The holiday of a moment. Those that follow the moon come first when two meet.
fn season(now: i64) -> Option<Season> {
    let (today, moon) = (taipei(now), lunar_date(now));
    let by_moon = match (moon.month, moon.day) {
        _ if moon.leap => None,
        _ if moon.festival() == Some("除夕") => Some(Season::Plum),
        (1, 1..=5) => Some(Season::Plum),
        (1, 14 | 15) => Some(Season::Lanterns),
        (5, 4 | 5) => Some(Season::Bamboo),
        (7, 6 | 7) => Some(Season::Meteors),
        (8, 14..=16) => Some(Season::Osmanthus),
        _ => None,
    };
    by_moon.or(match (today.month, today.day) {
        (12, 31) | (1, 1) | (10, 10) => Some(Season::Fireworks),
        (2, 13 | 14) => Some(Season::Hearts),
        (10, 29..=31) => Some(Season::Bats),
        (12, 20..=26) => Some(Season::Snow),
        _ => None,
    })
}

/// The layer for today, if today is a holiday. Where everything is depends on the clock, so the
/// next page that is loaded goes on where the last one was.
pub fn layer(now: i64) -> Option<Html> {
    season(now).map(|season| draw(season, now.rem_euclid(DAY) as f64 / 1000.0))
}

/// Spread evenly without looking regular: steps of irrational length around a circle.
fn spread(index: u32, step: f64) -> f64 {
    (f64::from(index) * step).fract()
}

fn draw(season: Season, clock: f64) -> Html {
    // The name of the style, how many there are, the smallest and largest size in pixels, and the
    // seconds that the nearest and the farthest one take.
    let (name, count, small, large, quick, slow) = match season {
        Season::Snow => ("snow", 40, 3.0, 8.0, 12.0, 21.0),
        Season::Fireworks => ("fireworks", 8, 130.0, 300.0, 8.0, 8.0),
        Season::Plum => ("plum", 28, 10.0, 22.0, 13.0, 22.0),
        Season::Lanterns => ("lanterns", 18, 14.0, 38.0, 22.0, 40.0),
        Season::Hearts => ("hearts", 22, 9.0, 20.0, 15.0, 26.0),
        Season::Bamboo => ("bamboo", 24, 16.0, 30.0, 12.0, 20.0),
        Season::Meteors => ("meteors", 20, 90.0, 210.0, 7.0, 7.0),
        Season::Osmanthus => ("osmanthus", 36, 8.0, 15.0, 14.0, 24.0),
        Season::Bats => ("bats", 12, 18.0, 44.0, 13.0, 26.0),
    };
    // Those that come and go take turns, so that there is always one to be seen.
    let turns = matches!(season, Season::Fireworks | Season::Meteors);
    let (across, start) = if turns { (0.414_213_562, 0.618_033_989) } else { (0.618_033_989, 0.569_840_291) };
    html! {
        // Tenths of a second, like all the times below: see the styles for Firefox.
        div class=(format!("season {name}")) aria-hidden="true" style=(format!("--clock:{clock:.1}s")) {
            @for index in 0..count {
                @let near = spread(index, 0.754_877_666);
                @let crystal = season == Season::Snow && index % 5 == 2;
                @let size = if crystal { 12.0 + 9.0 * near } else { small + (large - small) * near };
                @let time = slow - (slow - quick) * near;
                @let swing = 3.2 + 0.4 * (7.0 * spread(index, 0.732_050_808)).floor();
                @let style = format!(
                    "--x:{:.1}%;--y:{:.1}%;--size:{size:.1}px;--time:{time:.1}s;--since:-{:.1}s;--sway:{:.0}px;--swing:{swing:.1}s;--clear:{:.2};--steps:{:.0};--beats:{:.0}",
                    100.0 * spread(index + 1, across),
                    100.0 * spread(index + 1, 0.569_840_291),
                    time * spread(index, start),
                    14.0 + 26.0 * spread(index, 0.414_213_562),
                    0.5 + 0.45 * near,
                    (time * 10.0).round() * 6.0,
                    swing * 10.0,
                );
                i style=(style) { (shape(season, crystal)) }
            }
        }
    }
}

fn shape(season: Season, crystal: bool) -> Html {
    let petals = |count: u32, reach: f64, size: f64| {
        html! {
            @for petal in 0..count {
                circle cy=(-reach) r=(size) transform=(format!("rotate({})", petal * 360 / count)) {}
            }
        }
    };
    let inside = match season {
        Season::Snow if crystal => html! {
            @for turn in [0, 60, 120] {
                path transform=(format!("rotate({turn})")) d="M0-11V11M-3-9.5 0-6.5 3-9.5M-3 9.5 0 6.5 3 9.5" {}
            }
        },
        Season::Snow | Season::Meteors => return html! {},
        Season::Fireworks => html! {
            @for ray in 0..36 {
                @let (from, to) = if ray % 2 == 0 { (5.5, 10.6) } else { (3.2, 7.2) };
                path transform=(format!("rotate({})", ray * 10)) d=(format!("M0-{from}V-{to}")) {}
            }
        },
        Season::Plum => html! { (petals(5, 5.6, 4.7)) circle.heart r="2.6" {} },
        Season::Osmanthus => html! { (petals(4, 6.6, 4.7)) },
        Season::Lanterns => html! {
            path d="M-6 10-8.4-3.5C-8.4-13 8.4-13 8.4-3.5L6 10Z" {}
            path.heart d="M-4.4 10C-5.4 2 0-2 0-4 0-2 5.4 2 4.4 10Z" {}
        },
        Season::Hearts => html! { path d="M0 10C-17-1-9-14 0-5.5 9-14 17-1 0 10Z" {} },
        Season::Bamboo => html! { path d="M0-12C3.6-5 3.2 5 0 12-3.2 5-3.6-5 0-12Z" {} },
        Season::Bats => html! {
            path d="M0-3 1.1-5.6 1.9-3C4-3.4 6.4-7 12-6.6 9.6-4.4 9.4-1.8 9.9 1.4 7.4-.6 5.4 0 4.5 2.8 2.9 1.6 1 2.6 0 6-1 2.6-2.9 1.6-4.5 2.8-5.4 0-7.4-.6-9.9 1.4-9.4-1.8-9.6-4.4-12-6.6-6.4-7-4-3.4-1.9-3L-1.1-5.6Z" {}
        },
    };
    html! { svg viewBox="-12 -12 24 24" { (inside) } }
}

#[cfg(test)]
mod tests {
    use super::*;
    use baihu_core::time::parse_iso;

    #[test]
    fn every_holiday_has_its_days_in_taiwan() {
        for (moment, expected) in [
            ("2026-12-19T23:59:59+08:00", None),
            ("2026-12-20T00:00:00+08:00", Some(Season::Snow)),
            ("2026-12-26T23:59:59+08:00", Some(Season::Snow)),
            ("2026-12-27T00:00:00+08:00", None),
            ("2026-12-31T00:00:00+08:00", Some(Season::Fireworks)),
            ("2027-01-01T23:59:59+08:00", Some(Season::Fireworks)),
            ("2027-01-02T00:00:00+08:00", None),
            ("2026-02-15T12:00:00+08:00", None),
            ("2026-02-16T12:00:00+08:00", Some(Season::Plum)),
            ("2026-02-21T12:00:00+08:00", Some(Season::Plum)),
            ("2026-02-22T12:00:00+08:00", None),
            ("2026-03-03T12:00:00+08:00", Some(Season::Lanterns)),
            ("2027-02-14T12:00:00+08:00", Some(Season::Hearts)),
            ("2026-06-19T12:00:00+08:00", Some(Season::Bamboo)),
            ("2026-08-19T12:00:00+08:00", Some(Season::Meteors)),
            ("2026-09-25T12:00:00+08:00", Some(Season::Osmanthus)),
            ("2026-10-10T12:00:00+08:00", Some(Season::Fireworks)),
            ("2026-10-31T12:00:00+08:00", Some(Season::Bats)),
            ("2026-11-24T12:00:00+08:00", None),
            // The new year of the moon goes before Saint Valentine.
            ("2029-02-14T12:00:00+08:00", Some(Season::Plum)),
        ] {
            assert_eq!(season(parse_iso(moment).unwrap()), expected, "{moment}");
        }
    }

    /// The eggs add their styles to the page later, and the last animation of a name is the one that plays.
    #[test]
    fn no_animation_of_the_eggs_replaces_one_of_the_site() {
        let names = |css: &'static str| css.split("@keyframes ").skip(1).filter_map(|rest| rest.split('{').next()).collect::<Vec<_>>();
        let eggs = names(include_str!("../../../eggs/src/eggs.css"));
        assert!(eggs.contains(&"fall"));
        for css in [crate::assets::STYLES, include_str!("../../assets/styles/desk.css")] {
            for name in names(css) {
                assert!(!eggs.contains(&name), "{name}");
            }
        }
    }
}
