//! Page views, reactions and sign-ins: the rows visitors cause.

use super::{meta, set_meta};
use baihu_core::limits::REACTIONS;
use baihu_core::time::{DAY, day_key, day_start, local_day};
use rusqlite::{Connection, OptionalExtension, Row};
use sha2::{Digest, Sha256};
use std::collections::HashMap;

const TOTAL: &str = "lifetime_views";

#[derive(Clone, Debug, Default)]
pub struct Visit {
    pub id: i64,
    pub at: i64,
    pub ip: String,
    pub session: String,
    pub page: String,
    pub path: String,
    pub post_id: String,
    pub source: String,
    pub referrer: String,
    pub device: String,
    pub browser: String,
    pub os: String,
    pub country: String,
    pub region: String,
    pub city: String,
    pub user_agent: String,
}

/// Every view counts, repeats included.
pub fn record(connection: &Connection, visit: &Visit) -> rusqlite::Result<()> {
    let day = day_key(local_day(visit.at));
    connection
        .prepare_cached(
            "INSERT INTO daily_views (day, page, post_id, device, source, views) VALUES (?1, ?2, ?3, ?4, ?5, 1)
             ON CONFLICT (day, page, post_id, device, source) DO UPDATE SET views = views + 1",
        )?
        .execute((&day, &visit.page, &visit.post_id, &visit.device, &visit.source))?;
    if !visit.country.is_empty() {
        connection
            .prepare_cached(
                "INSERT INTO daily_regions (day, country, region, views) VALUES (?1, ?2, ?3, 1)
                 ON CONFLICT (day, country, region) DO UPDATE SET views = views + 1",
            )?
            .execute((&day, &visit.country, &visit.region))?;
    }
    insert(connection, visit)?;
    set_meta(connection, TOTAL, &(total(connection)? + 1).to_string())
}

/// Adds the row only, without counting it.
pub fn insert(connection: &Connection, visit: &Visit) -> rusqlite::Result<()> {
    connection
        .prepare_cached(
            "INSERT INTO visits (at, day, ip, session, page, path, post_id, source, referrer, device, browser, os, country, region, city, user_agent)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
        )?
        .execute((
            visit.at,
            day_key(local_day(visit.at)),
            &visit.ip,
            &visit.session,
            &visit.page,
            &visit.path,
            &visit.post_id,
            &visit.source,
            &visit.referrer,
            &visit.device,
            &visit.browser,
            &visit.os,
            &visit.country,
            &visit.region,
            &visit.city,
            &visit.user_agent,
        ))
        .map(drop)
}

pub fn total(connection: &Connection) -> rusqlite::Result<i64> {
    Ok(meta(connection, TOTAL)?.and_then(|value| value.parse().ok()).unwrap_or(0))
}

pub fn set_total(connection: &Connection, value: i64) -> rusqlite::Result<()> {
    set_meta(connection, TOTAL, &value.to_string())
}

pub fn today(connection: &Connection, now: i64) -> rusqlite::Result<i64> {
    connection
        .prepare_cached("SELECT COALESCE(SUM(views), 0) FROM daily_views WHERE day = ?1")?
        .query_row([day_key(local_day(now))], |row| row.get(0))
}

/// Views of every post since counting began.
pub fn views_of_posts(connection: &Connection) -> rusqlite::Result<HashMap<String, i64>> {
    connection
        .prepare("SELECT post_id, SUM(views) FROM daily_views WHERE post_id <> '' GROUP BY 1")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect()
}

pub type Counts = Vec<(String, i64)>;

#[derive(Debug, Default)]
pub struct Visitor {
    pub ip: String,
    pub views: i64,
    pub days: i64,
    pub first: i64,
    pub last: i64,
    pub place: String,
    pub browser: String,
    pub os: String,
    pub device: String,
}

#[derive(Debug, Default)]
pub struct Report {
    pub daily: Counts,
    pub total: i64,
    pub previous: i64,
    pub visitors: i64,
    pub returning: i64,
    pub sessions: i64,
    pub hourly: [i64; 24],
    pub pages: Counts,
    pub posts: Counts,
    pub sources: Counts,
    pub devices: Counts,
    pub browsers: Counts,
    pub systems: Counts,
    pub referrers: Counts,
    pub places: Vec<(String, i64, i64)>,
    pub top: Vec<Visitor>,
}

/// `臺灣 新北市 新莊區`, leaving out what is unknown.
pub fn place(country: &str, region: &str, city: &str) -> String {
    [country, region, city].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ")
}

pub fn report(connection: &Connection, now: i64, days: i64) -> rusqlite::Result<Report> {
    let today = local_day(now);
    let first = today - days + 1;
    let (from, to, before) = (day_key(first), day_key(today), day_key(first - days));
    let counts = |sql: &str| -> rusqlite::Result<Counts> {
        connection.prepare(sql)?.query_map([&from, &to], |row| Ok((row.get(0)?, row.get(1)?)))?.collect()
    };
    let totals = |column: &str, limit: u32| {
        counts(&format!(
            "SELECT {column}, SUM(views) AS n FROM daily_views WHERE day BETWEEN ?1 AND ?2 AND {column} <> '' GROUP BY 1 ORDER BY n DESC, 1 LIMIT {limit}"
        ))
    };
    let visits = |column: &str| {
        counts(&format!(
            "SELECT {column}, COUNT(*) AS n FROM visits WHERE day BETWEEN ?1 AND ?2 AND {column} <> '' GROUP BY 1 ORDER BY n DESC, 1 LIMIT 12"
        ))
    };
    let by_day: HashMap<String, i64> = totals("day", 400)?.into_iter().collect();
    let daily: Counts = (first..=today).map(day_key).map(|day| (day.clone(), by_day.get(&day).copied().unwrap_or(0))).collect();
    let (visitors, sessions) = connection.query_row(
        "SELECT COUNT(DISTINCT ip), COUNT(DISTINCT NULLIF(session, '')) FROM visits WHERE day BETWEEN ?1 AND ?2",
        [&from, &to],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let mut hourly = [0; 24];
    for (hour, views) in
        counts("SELECT CAST((at / 3600000 + 8) % 24 AS TEXT), COUNT(*) FROM visits WHERE day BETWEEN ?1 AND ?2 GROUP BY 1")?
    {
        if let Some(slot) = hour.parse::<usize>().ok().and_then(|hour| hourly.get_mut(hour)) {
            *slot = views;
        }
    }
    Ok(Report {
        total: daily.iter().map(|(_, views)| views).sum(),
        daily,
        previous: connection.query_row(
            "SELECT COALESCE(SUM(views), 0) FROM daily_views WHERE day >= ?1 AND day < ?2",
            [&before, &from],
            |row| row.get(0),
        )?,
        visitors,
        sessions,
        returning: connection.query_row(
            "SELECT COUNT(*) FROM (SELECT ip FROM visits WHERE day BETWEEN ?1 AND ?2 GROUP BY ip HAVING COUNT(DISTINCT day) > 1)",
            [&from, &to],
            |row| row.get(0),
        )?,
        hourly,
        pages: totals("page", 20)?,
        posts: totals("post_id", 12)?,
        sources: totals("source", 8)?,
        devices: totals("device", 8)?,
        browsers: visits("browser")?,
        systems: visits("os")?,
        referrers: visits("referrer")?,
        places: connection
            .prepare(
                "SELECT country, region, city, COUNT(*) AS n, COUNT(DISTINCT ip) FROM visits
                 WHERE day BETWEEN ?1 AND ?2 AND country <> '' GROUP BY 1, 2, 3 ORDER BY n DESC, 1, 2, 3 LIMIT 24",
            )?
            .query_map([&from, &to], |row| {
                let (country, region, city): (String, String, String) = (row.get(0)?, row.get(1)?, row.get(2)?);
                Ok((place(&country, &region, &city), row.get(3)?, row.get(4)?))
            })?
            .collect::<rusqlite::Result<_>>()?,
        // The columns that are not aggregated come from the row with MAX(at): the latest visit.
        top: connection
            .prepare(
                "SELECT ip, COUNT(*) AS n, COUNT(DISTINCT day), MIN(at), MAX(at), country, region, city, browser, os, device
                 FROM visits WHERE day BETWEEN ?1 AND ?2 GROUP BY ip ORDER BY n DESC, MAX(at) DESC LIMIT 50",
            )?
            .query_map([&from, &to], |row| {
                let (country, region, city): (String, String, String) = (row.get(5)?, row.get(6)?, row.get(7)?);
                Ok(Visitor {
                    ip: row.get(0)?,
                    views: row.get(1)?,
                    days: row.get(2)?,
                    first: row.get(3)?,
                    last: row.get(4)?,
                    place: place(&country, &region, &city),
                    browser: row.get(8)?,
                    os: row.get(9)?,
                    device: row.get(10)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?,
    })
}

/// Newest first, continuing below `before` when it is given.
pub fn list(connection: &Connection, ip: Option<&str>, before: Option<i64>, limit: i64) -> rusqlite::Result<Vec<Visit>> {
    let read = |row: &Row| {
        Ok(Visit {
            id: row.get("id")?,
            at: row.get("at")?,
            ip: row.get("ip")?,
            session: row.get("session")?,
            page: row.get("page")?,
            path: row.get("path")?,
            post_id: row.get("post_id")?,
            source: row.get("source")?,
            referrer: row.get("referrer")?,
            device: row.get("device")?,
            browser: row.get("browser")?,
            os: row.get("os")?,
            country: row.get("country")?,
            region: row.get("region")?,
            city: row.get("city")?,
            user_agent: row.get("user_agent")?,
        })
    };
    connection
        .prepare("SELECT * FROM visits WHERE (?1 IS NULL OR ip = ?1) AND id < ?2 ORDER BY id DESC LIMIT ?3")?
        .query_map((ip, before.unwrap_or(i64::MAX), limit), read)?
        .collect()
}

/// Drops single visits after `visit_days`, and daily totals after 400 days.
pub fn prune(connection: &Connection, now: i64, visit_days: i64) -> rusqlite::Result<usize> {
    let today = local_day(now);
    let old = connection.execute("DELETE FROM visits WHERE at < ?1", [day_start(today) - visit_days * DAY])?;
    connection.execute("DELETE FROM daily_regions WHERE day < ?1", [day_key(today - 400)])?;
    connection.execute("DELETE FROM daily_views WHERE day < ?1", [day_key(today - 400)])?;
    connection.execute("DELETE FROM sessions WHERE expires_at < ?1", [now])?;
    connection.execute("DELETE FROM guest_sessions WHERE expires_at < ?1", [now])?;
    Ok(old)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reactions {
    pub counts: [i64; REACTIONS.len()],
    pub mine: [bool; REACTIONS.len()],
}

/// Tells visitors apart without keeping their address.
pub fn voter(secret: &str, ip: &str) -> String {
    Sha256::digest(format!("{secret}|reaction|{ip}")).iter().take(16).map(|byte| format!("{byte:02x}")).collect()
}

pub fn reactions(connection: &Connection, post_id: &str, voter: &str) -> rusqlite::Result<Reactions> {
    let mut result = Reactions::default();
    let mut statement =
        connection.prepare_cached("SELECT kind, COUNT(*), MAX(voter = ?2) FROM reactions WHERE post_id = ?1 GROUP BY kind")?;
    let mut rows = statement.query((post_id, voter))?;
    while let Some(row) = rows.next()? {
        let kind: String = row.get(0)?;
        if let Some(index) = REACTIONS.iter().position(|(id, ..)| *id == kind) {
            result.counts[index] = row.get(1)?;
            result.mine[index] = row.get(2)?;
        }
    }
    Ok(result)
}

pub fn toggle_reaction(connection: &Connection, post_id: &str, kind: &str, voter: &str, now: i64) -> rusqlite::Result<Reactions> {
    let removed = connection.execute("DELETE FROM reactions WHERE post_id = ?1 AND kind = ?2 AND voter = ?3", (post_id, kind, voter))?;
    if removed == 0 {
        connection.execute("INSERT INTO reactions (post_id, kind, voter, at) VALUES (?1, ?2, ?3, ?4)", (post_id, kind, voter, now))?;
    }
    reactions(connection, post_id, voter)
}

pub struct Session {
    pub token: String,
    pub ip: String,
    pub browser: String,
    pub created_at: i64,
    pub expires_at: i64,
}

pub fn add_session(connection: &Connection, session: &Session) -> rusqlite::Result<()> {
    connection
        .execute(
            "INSERT INTO sessions (token, ip, browser, created_at, expires_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            (&session.token, &session.ip, &session.browser, session.created_at, session.expires_at),
        )
        .map(drop)
}

/// When a session ends, or `None` when there is no such session any more.
pub fn session_until(connection: &Connection, token: &str, now: i64) -> rusqlite::Result<Option<i64>> {
    connection
        .prepare_cached("SELECT expires_at FROM sessions WHERE token = ?1 AND expires_at > ?2")?
        .query_row((token, now), |row| row.get(0))
        .optional()
}

pub fn sessions(connection: &Connection, now: i64) -> rusqlite::Result<Vec<Session>> {
    connection
        .prepare_cached("SELECT token, ip, browser, created_at, expires_at FROM sessions WHERE expires_at > ?1 ORDER BY created_at DESC")?
        .query_map([now], |row| {
            Ok(Session { token: row.get(0)?, ip: row.get(1)?, browser: row.get(2)?, created_at: row.get(3)?, expires_at: row.get(4)? })
        })?
        .collect()
}

pub fn end_session(connection: &Connection, token: &str) -> rusqlite::Result<bool> {
    connection.execute("DELETE FROM sessions WHERE token = ?1", [token]).map(|rows| rows > 0)
}

pub fn end_other_sessions(connection: &Connection, token: &str) -> rusqlite::Result<usize> {
    connection.execute("DELETE FROM sessions WHERE token <> ?1", [token])
}

#[cfg(test)]
mod tests {
    use super::*;
    use baihu_core::time::parse_iso;

    fn visit(at: i64, ip: &str, page: &str) -> Visit {
        Visit {
            at,
            ip: ip.into(),
            page: page.into(),
            device: "desktop".into(),
            source: "direct".into(),
            country: "臺灣".into(),
            region: "新北市".into(),
            browser: "Firefox".into(),
            ..Visit::default()
        }
    }

    #[test]
    fn counts_and_reports() {
        let db = crate::testing::database();
        let now = parse_iso("2026-12-22T14:00:00Z").unwrap();
        db.write_now(|c| {
            for at in [now, now, now - DAY, now - 8 * DAY] {
                record(c, &visit(at, "1.1.1.1", "home"))?;
            }
            record(c, &Visit { post_id: "p".into(), ..visit(now, "2.2.2.2", "article") })?;
            assert_eq!((total(c)?, today(c, now)?, views_of_posts(c)?["p"]), (5, 3, 1));
            let week = report(c, now, 7)?;
            assert_eq!((week.total, week.previous, week.visitors, week.returning), (4, 1, 2, 1));
            assert_eq!(week.daily.len(), 7);
            assert_eq!(week.daily[6], ("2026-12-22".into(), 3));
            assert_eq!(week.hourly[22], 4, "hours are in Taiwan time");
            assert_eq!(week.places, [("臺灣 新北市".into(), 4, 2)]);
            assert_eq!((week.top[0].ip.as_str(), week.top[0].views, week.top[0].last), ("1.1.1.1", 3, now));
            assert_eq!(list(c, Some("1.1.1.1"), None, 10)?.len(), 4);
            assert_eq!(list(c, None, Some(3), 10)?.len(), 2);
            assert_eq!(prune(c, now, 5)?, 1);
            assert_eq!(total(c)?, 5, "the lifetime total never goes down");
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn reactions_toggle() {
        let db = crate::testing::database();
        db.write_now(|c| {
            toggle_reaction(c, "p", "like", "a", 1)?;
            let both = toggle_reaction(c, "p", "like", "b", 1)?;
            assert_eq!((both.counts, both.mine), ([2, 0, 0, 0], [true, false, false, false]));
            assert_eq!(toggle_reaction(c, "p", "like", "b", 1)?.counts, [1, 0, 0, 0]);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn sessions_expire() {
        let db = crate::testing::database();
        db.write_now(|c| {
            for (token, expires_at) in [("a", 10), ("b", 20)] {
                add_session(c, &Session { token: token.into(), ip: String::new(), browser: String::new(), created_at: 0, expires_at })?;
            }
            assert_eq!(sessions(c, 15)?.len(), 1);
            assert_eq!((session_until(c, "a", 15)?, session_until(c, "b", 15)?), (None, Some(20)));
            assert_eq!(end_other_sessions(c, "b")?, 1);
            assert!(end_session(c, "b")?);
            Ok(())
        })
        .unwrap();
    }
}
