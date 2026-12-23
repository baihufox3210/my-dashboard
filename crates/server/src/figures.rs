//! What an account on GitHub did in the past year. The repository of its profile draws that once a
//! day, so nobody needs a key for it: the server reads the numbers out of those pictures, and the
//! page draws them its own way.

use crate::db::Db;
use crate::db::content::{save_setting, setting};
use crate::error::Result;
use baihu_core::time::{DAY, HOUR};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

const KEY: &str = "github";
/// The pictures change once a day, at a time that is not always the same.
const FRESH: i64 = 3 * HOUR;
/// Between two days in the picture with the snake.
const STEP: f64 = 16.0;
/// Nobody has more to say than this.
const MOST: usize = 12;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Figures {
    /// What was counted, and the result as it is written in the picture.
    pub numbers: Vec<(String, String)>,
    /// Languages and their share in percent.
    pub languages: Vec<(String, f64)>,
    /// How busy each day was, from 0 to 4.
    pub days: String,
    /// The last of them, counted from 1970.
    pub until: i64,
    pub asked_at: i64,
}

/// By the name of the account in small letters.
pub type Accounts = BTreeMap<String, Figures>;

pub fn load(connection: &rusqlite::Connection) -> rusqlite::Result<Accounts> {
    Ok(setting(connection, KEY)?.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default())
}

/// Asks for what is missing or old, and forgets accounts that nobody mentions any more. Says
/// whether pages have something new to show. What there is stays when GitHub does not answer.
pub fn renew(db: &Db, accounts: &[String], now: i64, fetch: impl Fn(&str) -> std::result::Result<Option<Vec<u8>>, String>) -> Result<bool> {
    let known = db.read_now(load)?;
    let mut kept = Accounts::new();
    for login in accounts.iter().map(|login| login.to_ascii_lowercase()) {
        let old = known.get(&login).cloned();
        if old.as_ref().is_some_and(|old| now - old.asked_at < FRESH) {
            kept.extend(old.map(|old| (login, old)));
            continue;
        }
        match Figures::ask(&login, now, old.as_ref(), &fetch) {
            Ok(figures) => {
                kept.insert(login, figures);
            }
            Err(problem) => {
                tracing::warn!(login, problem, "no numbers from GitHub this time");
                kept.extend(old.map(|old| (login, old)));
            }
        }
    }
    if kept == known {
        return Ok(false);
    }
    db.write_now(|c| save_setting(c, KEY, &serde_json::to_string(&kept).unwrap_or_default(), now))?;
    let shown = |accounts: &Accounts| {
        accounts.iter().map(|(login, figures)| (login.clone(), Figures { asked_at: 0, ..figures.clone() })).collect::<Accounts>()
    };
    Ok(shown(&kept) != shown(&known))
}

impl Figures {
    fn ask(
        login: &str,
        now: i64,
        old: Option<&Self>,
        fetch: impl Fn(&str) -> std::result::Result<Option<Vec<u8>>, String>,
    ) -> std::result::Result<Self, String> {
        let picture = |name: &str| {
            let found = fetch(&format!("https://raw.githubusercontent.com/{login}/{login}/HEAD/charts/{name}.svg"))?;
            Ok::<String, String>(found.map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default())
        };
        let (days, weekday) = days(&picture("snake")?).unwrap_or_default();
        // The picture only says which day of the week the last one is. The same days are still those
        // of the first time they were here. GitHub's days end at midnight in Greenwich.
        let today = now.div_euclid(DAY);
        let until = old.filter(|old| old.days == days).map_or(today - (today + 4 - weekday).rem_euclid(7), |old| old.until);
        Ok(Self { numbers: numbers(&picture("overview")?), languages: languages(&picture("languages")?), days, until, asked_at: now })
    }
}

/// The words in a picture two by two, without its title in two languages.
fn pairs(picture: &str) -> Vec<(String, String)> {
    let words = picture.split("<text").skip(1).filter_map(|part| {
        let inside = part.split_once('>')?.1.split_once("</text>")?.0;
        let words: String = inside
            .split('<')
            .enumerate()
            .map(|(at, part)| if at == 0 { part } else { part.split_once('>').map_or("", |part| part.1) })
            .collect();
        let words = words.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#x27;", "'").replace("&amp;", "&");
        Some(words.trim().chars().take(60).collect::<String>())
    });
    let words: Vec<String> = words.skip(2).take(2 * MOST).collect();
    words.chunks_exact(2).map(|pair| (pair[0].clone(), pair[1].clone())).collect()
}

fn numbers(picture: &str) -> Vec<(String, String)> {
    pairs(picture).into_iter().map(|(number, name)| (name, number)).collect()
}

fn languages(picture: &str) -> Vec<(String, f64)> {
    let share = |text: &str| text.strip_suffix('%')?.parse().ok().filter(|share| (0.0..=100.0).contains(share));
    pairs(picture).into_iter().filter_map(|(name, text)| Some((name, share(&text)?))).collect()
}

/// How busy the days were, and the weekday of the last one, from 0 for a Sunday. Every column of the
/// picture is a week.
fn days(picture: &str) -> Option<(String, i64)> {
    // `.c.c1f{fill:var(--c2);…}` says how busy the day was that this class belongs to.
    let rule = |rule: &str| {
        let (class, colour) = rule.split_once("{fill:var(--c")?;
        Some((class.to_owned(), colour.chars().next().filter(|c| ('0'..='4').contains(c))?))
    };
    let busy: HashMap<String, char> = picture.split(".c.").skip(1).filter_map(rule).collect();
    let mut days = Vec::new();
    for cell in picture.split("<rect class=\"c").skip(1) {
        let (class, rest) = cell.split_once('"')?;
        let place = |name: &str| rest.split_once(&format!(" {name}=\""))?.1.split_once('"')?.0.parse::<f64>().ok();
        let (week, day) = ((place("x")? / STEP) as i64, (place("y")? / STEP) as i64);
        days.push((week * 7 + day, busy.get(class.trim()).copied().unwrap_or('0')));
    }
    days.sort_unstable();
    let whole = days.windows(2).all(|pair| pair[1].0 == pair[0].0 + 1) && (1..=400).contains(&days.len());
    whole.then(|| (days.iter().map(|(_, busy)| busy).collect(), days[days.len() - 1].0 % 7))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const OVERVIEW: &str = "<svg><title>GitHub 數據</title><text x=\"48\" y=\"48\">NUMBERS</text><text>數據</text><g><text font-size=\"28\">1,327</text>\
        <text>過去一年貢獻</text></g><text>26 天</text><text>最長<tspan x=\"1\">連續</tspan></text></svg>";
    const LANGUAGES: &str = "<text>LANGUAGES</text><text>語言比例</text><text>Rust</text><text>64.9%</text><text>C&amp;C</text><text>3.6%</text><text>?</text><text>many</text>";

    /// Two weeks and a day, as `Platane/snk` draws them.
    fn snake() -> String {
        let busy = [(0, 3, 1), (1, 0, 4), (2, 0, 2)];
        let rules: String =
            busy.iter().enumerate().map(|(at, (.., busy))| format!(".c.c{at}{{fill:var(--c{busy});animation-name:c{at}}}")).collect();
        let cells: String = (0..15)
            .map(|day| {
                let (week, day) = (day / 7, day % 7);
                let class = busy.iter().position(|(w, d, _)| (*w, *d) == (week, day)).map_or(String::new(), |at| format!(" c{at}"));
                format!("<rect class=\"c{class}\" x=\"{}\" y=\"{}\" rx=\"2\" ry=\"2\"/>", week * 16 + 2, day * 16 + 2)
            })
            .collect();
        format!(
            "<svg><style>.c{{fill:var(--ce)}}{rules}</style>{cells}<rect class=\"u u0\" x=\"1\"/><rect class=\"s s0\" x=\"0.8\"/></svg>"
        )
    }

    #[test]
    fn reads_the_pictures() {
        let pair = |name: &str, number: &str| (name.to_owned(), number.to_owned());
        assert_eq!(numbers(OVERVIEW), [pair("過去一年貢獻", "1,327"), pair("最長連續", "26 天")]);
        assert_eq!(languages(LANGUAGES), [("Rust".to_owned(), 64.9), ("C&C".to_owned(), 3.6)]);
        assert_eq!(days(&snake()), Some(("000100040000002".into(), 0)));
        for odd in ["", "<svg>", "<text", "<text>a</text>", "<rect class=\"c", "<rect class=\"c\" x=\"1\"/>", "404: Not Found"] {
            assert_eq!((numbers(odd).len(), languages(odd).len(), days(odd)), (0, 0, None), "{odd}");
        }
        assert_eq!(days(&snake().replace("<rect class=\"c\" x=\"2\" y=\"34\"", "<i ")), None, "a day is missing");
    }

    #[test]
    fn asks_now_and_then() {
        let db = crate::testing::database();
        let asked = RefCell::new(Vec::new());
        let answer = |address: &str| {
            asked.borrow_mut().push(address.to_owned());
            let picture = if address.contains("overview") {
                OVERVIEW.to_owned()
            } else if address.contains("languages") {
                LANGUAGES.into()
            } else {
                snake()
            };
            Ok(Some(picture.into_bytes()))
        };
        let accounts = ["Octocat".to_owned()];
        // Wednesday, 23 December 2026
        let now = 20_810 * DAY + 5 * HOUR;
        assert!(renew(&db, &accounts, now, answer).unwrap());
        assert_eq!(asked.borrow().len(), 3);
        assert!(asked.borrow().contains(&"https://raw.githubusercontent.com/octocat/octocat/HEAD/charts/snake.svg".to_owned()));
        let known = db.read_now(load).unwrap();
        assert_eq!((known["octocat"].until, known["octocat"].days.len()), (20_807, 15), "the last Sunday");

        assert!(!renew(&db, &accounts, now + HOUR, answer).unwrap());
        assert_eq!(asked.borrow().len(), 3, "it is still fresh");
        assert!(!renew(&db, &accounts, now + 8 * DAY, answer).unwrap(), "nothing has changed");
        assert_eq!(asked.borrow().len(), 6);
        assert_eq!(db.read_now(load).unwrap()["octocat"].until, 20_807);

        assert!(!renew(&db, &accounts, now + 9 * DAY, |_| Err("no answer".into())).unwrap());
        assert_eq!(db.read_now(load).unwrap()["octocat"].numbers.len(), 2, "what there was stays");
        assert!(renew(&db, &["nobody".to_owned()], now, |_| Ok(None)).unwrap());
        assert_eq!(db.read_now(load).unwrap()["nobody"].numbers, []);
    }
}
