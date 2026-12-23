//! Messages from visitors, the replies to them, and the visitors who signed in with GitHub.

use super::record;
use crate::error::{Error, Result};
use baihu_core::{greeting, limits, text};
use rusqlite::{Connection, OptionalExtension, Row};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub message: String,
    pub mood: String,
    pub ip: String,
    pub reply: String,
    pub replied_at: Option<i64>,
    pub created_at: i64,
    /// The GitHub account of whoever wrote it, or empty for an anonymous message.
    pub github: String,
}

/// The name on messages from visitors who did not sign in.
pub const ANONYMOUS: &str = "匿名";

/// A visitor signed in with GitHub.
#[derive(Clone, Debug, PartialEq)]
pub struct Guest {
    pub login: String,
    pub name: String,
}

/// What a visitor typed, checked but not saved yet.
pub struct Message {
    pub name: String,
    pub message: String,
    pub mood: String,
}

impl Message {
    pub fn check(name: &str, message: &str, mood: &str) -> Result<Self> {
        let clean =
            |text: &str| text.replace("\r\n", "\n").chars().filter(|c| *c == '\n' || !c.is_control()).collect::<String>().trim().to_owned();
        let (name, message) = (text::squeeze(&clean(name)), clean(message));
        if name.is_empty() || message.is_empty() {
            return Err(Error::invalid("名字和留言都要填。"));
        }
        if name.chars().count() > limits::GUEST_NAME || message.chars().count() > limits::GUEST_MESSAGE {
            return Err(Error::invalid(format!("名字最多 {} 個字，留言最多 {} 個字。", limits::GUEST_NAME, limits::GUEST_MESSAGE)));
        }
        if greeting::is_low_effort(&message) {
            return Err(Error::invalid(greeting::REPLY));
        }
        let lower = message.to_lowercase();
        if lower.matches("http://").count() + lower.matches("https://").count() + lower.matches("www.").count() > limits::GUEST_LINKS {
            return Err(Error::invalid(format!("留言最多放 {} 個連結。", limits::GUEST_LINKS)));
        }
        let mood = if limits::MOODS.iter().any(|(id, ..)| *id == mood) { mood } else { "wave" };
        Ok(Self { name, message, mood: mood.to_owned() })
    }
}

fn read(row: &Row) -> rusqlite::Result<Entry> {
    Ok(Entry {
        id: row.get(0)?,
        name: row.get(1)?,
        message: row.get(2)?,
        mood: row.get(3)?,
        ip: row.get(4)?,
        reply: row.get(5)?,
        replied_at: row.get(6)?,
        created_at: row.get(7)?,
        github: row.get(8)?,
    })
}

const COLUMNS: &str = "id, name, message, mood, ip, reply, replied_at, created_at, github";

pub fn page(connection: &Connection, offset: i64, limit: i64) -> rusqlite::Result<Vec<Entry>> {
    connection
        .prepare_cached(&format!("SELECT {COLUMNS} FROM guestbook ORDER BY created_at DESC, id LIMIT ?2 OFFSET ?1"))?
        .query_map([offset, limit], read)?
        .collect()
}

pub fn count(connection: &Connection) -> rusqlite::Result<i64> {
    connection.prepare_cached("SELECT COUNT(*) FROM guestbook")?.query_row([], |row| row.get(0))
}

pub fn unanswered(connection: &Connection) -> rusqlite::Result<i64> {
    connection.query_row("SELECT COUNT(*) FROM guestbook WHERE reply = ''", [], |row| row.get(0))
}

pub fn insert(connection: &Connection, entry: &Entry) -> rusqlite::Result<()> {
    connection
        .prepare_cached(&format!("INSERT INTO guestbook ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)"))?
        .execute((
            &entry.id,
            &entry.name,
            &entry.message,
            &entry.mood,
            &entry.ip,
            &entry.reply,
            entry.replied_at,
            entry.created_at,
            &entry.github,
        ))
        .map(drop)
}

/// The same words from the same address within a day, which is a double submit or spam.
pub fn repeated(connection: &Connection, ip: &str, message: &str, since: i64) -> rusqlite::Result<bool> {
    let found =
        connection
            .query_row("SELECT 1 FROM guestbook WHERE ip = ?1 AND message = ?2 AND created_at >= ?3", (ip, message, since), |_| Ok(()));
    found.optional().map(|found| found.is_some())
}

/// Saves a reply, or removes it when `reply` is empty.
pub fn answer(connection: &Connection, id: &str, reply: &str, now: i64) -> rusqlite::Result<bool> {
    let at = (!reply.is_empty()).then_some(now);
    let changed = connection.execute("UPDATE guestbook SET reply = ?2, replied_at = ?3 WHERE id = ?1", (id, reply, at))? > 0;
    if changed && !reply.is_empty() {
        let name: String = connection.query_row("SELECT name FROM guestbook WHERE id = ?1", [id], |row| row.get(0))?;
        record(connection, "replied", "guestbook", &name)?;
    }
    Ok(changed)
}

pub fn delete(connection: &Connection, id: &str) -> rusqlite::Result<bool> {
    let name: Option<String> = connection.query_row("SELECT name FROM guestbook WHERE id = ?1", [id], |row| row.get(0)).optional()?;
    let Some(name) = name else { return Ok(false) };
    connection.execute("DELETE FROM guestbook WHERE id = ?1", [id])?;
    record(connection, "deleted", "guestbook", &name)?;
    Ok(true)
}

/// `token` is the hash of what the browser holds.
pub fn add_guest(connection: &Connection, token: &str, github_id: i64, guest: &Guest, now: i64, until: i64) -> rusqlite::Result<()> {
    connection
        .execute(
            "INSERT INTO guest_sessions (token, github_id, login, name, created_at, expires_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            (token, github_id, &guest.login, &guest.name, now, until),
        )
        .map(drop)
}

pub fn guest(connection: &Connection, token: &str, now: i64) -> rusqlite::Result<Option<Guest>> {
    connection
        .prepare_cached("SELECT login, name FROM guest_sessions WHERE token = ?1 AND expires_at > ?2")?
        .query_row((token, now), |row| Ok(Guest { login: row.get(0)?, name: row.get(1)? }))
        .optional()
}

/// The GitHub accounts that wrote something or are signed in.
pub fn accounts(connection: &Connection, now: i64) -> rusqlite::Result<Vec<String>> {
    connection
        .prepare(
            "SELECT lower(github) FROM guestbook WHERE github != '' UNION SELECT lower(login) FROM guest_sessions WHERE expires_at > ?1",
        )?
        .query_map([now], |row| row.get(0))?
        .collect()
}

pub fn end_guest(connection: &Connection, token: &str) -> rusqlite::Result<()> {
    connection.execute("DELETE FROM guest_sessions WHERE token = ?1", [token]).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_messages() {
        let ok = Message::check(" 阿 明\n", "你好，\r\n網站很漂亮\u{7}", "coffee").unwrap();
        assert_eq!((ok.name.as_str(), ok.message.as_str(), ok.mood.as_str()), ("阿明", "你好，\n網站很漂亮", "coffee"));
        assert_eq!(Message::check("a", "很漂亮", "angry").unwrap().mood, "wave");
        assert_eq!(Message::check("a", "特選", "wave").err().unwrap().message, greeting::REPLY);
        for (name, message) in [
            ("", "嗯嗯"),
            ("a", " "),
            ("字字字字字字字字字字字字字字字字字字字字字字字字字", "嗯嗯"),
            ("a", "www.a.b https://c.d http://e.f"),
        ] {
            assert!(Message::check(name, message, "wave").is_err(), "{name} {message}");
        }
    }

    #[test]
    fn knows_the_accounts_that_need_a_picture() {
        let db = crate::testing::database();
        let written = |id: &str, github: &str| Entry { id: id.into(), github: github.into(), ..Entry::default() };
        let guest = |login: &str| Guest { login: login.into(), name: "a".into() };
        db.write_now(|c| {
            for entry in [written("1", ""), written("2", "Octocat"), written("3", "octocat")] {
                insert(c, &entry)?;
            }
            add_guest(c, "x", 1, &guest("reader"), 0, 9)?;
            add_guest(c, "y", 2, &guest("long-gone"), 0, 5)
        })
        .unwrap();
        assert_eq!(db.read_now(|c| accounts(c, 7)).unwrap(), ["octocat", "reader"]);
    }

    #[test]
    fn stores_answers_and_deletes() {
        let db = crate::testing::database();
        db.write_now(|c| {
            for n in 0..5 {
                let entry = Entry {
                    id: n.to_string(),
                    name: "a".into(),
                    message: n.to_string(),
                    mood: "wave".into(),
                    ip: "1.1.1.1".into(),
                    reply: String::new(),
                    replied_at: None,
                    created_at: n,
                    github: String::new(),
                };
                insert(c, &entry)?;
            }
            assert_eq!(page(c, 1, 2)?.iter().map(|e| e.id.clone()).collect::<Vec<_>>(), ["3", "2"]);
            assert!(answer(c, "3", "謝謝", 9)? && !answer(c, "x", "謝謝", 9)?);
            assert_eq!((count(c)?, unanswered(c)?), (5, 4));
            assert!(repeated(c, "1.1.1.1", "4", 4)? && !repeated(c, "1.1.1.1", "4", 5)?);
            assert!(delete(c, "3")? && !delete(c, "3")?);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn remembers_guests_until_they_leave() {
        let db = crate::testing::database();
        db.write_now(|c| {
            let guest = Guest { login: "octocat".into(), name: "The Octocat".into() };
            add_guest(c, "t", 583_231, &guest, 0, 10)?;
            assert_eq!(super::guest(c, "t", 5)?, Some(guest));
            assert_eq!(super::guest(c, "t", 10)?, None, "expired");
            assert_eq!(super::guest(c, "x", 5)?, None);
            end_guest(c, "t")?;
            assert_eq!(super::guest(c, "t", 5)?, None);
            Ok(())
        })
        .unwrap();
    }
}
