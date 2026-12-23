//! Everything that is not a post: the profile, friends, music and uploaded files.

use super::posts::{too_long, web_address};
use crate::error::{Error, Result};
use baihu_core::crop::Crop;
use baihu_core::limits;
use rusqlite::{Connection, OptionalExtension, Row};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// `/uploads/<name>` with nothing else in it.
pub fn is_upload(url: &str) -> bool {
    upload_name(url).is_some()
}

pub fn upload_name(url: &str) -> Option<&str> {
    let name = url.strip_prefix("/uploads/")?;
    valid_name(name).then_some(name)
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 120
        && !name.starts_with('.')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Social {
    pub name: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Site {
    pub site_name: String,
    pub name: String,
    pub quote: String,
    pub avatar: String,
    pub socials: Vec<Social>,
    pub avatar_messages: Vec<String>,
    /// The introduction, written as code; see `baihu_core::story`. It has a setting of its own,
    /// which programs from before it do not touch. Nothing means that there never was one.
    #[serde(skip)]
    pub story: Option<String>,
    /// What those programs show in its place.
    pub introduction: String,
    pub tags: Vec<String>,
    pub update_title: String,
    pub update_text: String,
    pub biography: String,
}

impl Default for Site {
    fn default() -> Self {
        let social = |name: &str, url: &str| Social { name: name.into(), url: url.into() };
        Self {
            site_name: "Baihu Personal Website".into(),
            name: "baihu".into(),
            introduction: "喜歡動手做，也喜歡把有趣的想法變成作品。".into(),
            quote: "Stay curious, keep building.".into(),
            avatar: String::new(),
            socials: vec![
                social("Instagram", "https://www.instagram.com/baihu3210"),
                social("Discord", "https://discord.com/users/808972376619483137"),
                social("GitHub", "https://github.com/baihufox3210"),
            ],
            tags: Vec::new(),
            avatar_messages: ["嗨，歡迎來逛逛！ (｡•̀ᴗ-)✧", "今天也要保持好奇心！ (ง •̀_•́)ง", "謝謝你來看我的網站～ (´▽`ʃ♡ƪ)"]
                .map(Into::into)
                .into(),
            story: None,
            update_title: "最近在做什麼".into(),
            update_text: "目前專注在機器人、程式與新點子的實作。".into(),
            biography: String::new(),
        }
    }
}

impl Site {
    pub fn story(&self) -> &str {
        self.story.as_deref().unwrap_or_default()
    }

    pub fn clean(mut self) -> Result<Self> {
        for text in [&mut self.site_name, &mut self.name, &mut self.quote, &mut self.avatar].into_iter().chain(&mut self.story) {
            *text = text.trim().replace("\r\n", "\n");
        }
        self.socials.retain(|social| !social.name.trim().is_empty() || !social.url.trim().is_empty());
        self.avatar_messages.retain(|message| !message.trim().is_empty());
        if self.site_name.is_empty() || self.name.is_empty() {
            return Err(Error::invalid("網站名稱和名字都要填。"));
        }
        too_long("網站名稱", &self.site_name, limits::SITE_NAME)?;
        too_long("名字", &self.name, limits::NAME)?;
        too_long("座右銘", &self.quote, limits::QUOTE)?;
        too_long("自我介紹", self.story(), limits::STORY)?;
        if self.socials.len() > limits::SOCIALS || self.avatar_messages.len() > limits::AVATAR_MESSAGES {
            return Err(Error::invalid("連結或頭像小語太多了。"));
        }
        for social in &mut self.socials {
            social.name = social.name.trim().to_owned();
            social.url = social.url.trim().to_owned();
            too_long("連結名稱", &social.name, limits::SOCIAL_NAME)?;
            too_long("連結", &social.url, limits::URL)?;
            if social.name.is_empty() || !(web_address(&social.url) || social.url.starts_with("mailto:")) {
                return Err(Error::invalid(format!("「{}」要有名稱，連結要用 https:// 或 mailto: 開頭。", social.name)));
            }
        }
        for message in &self.avatar_messages {
            too_long("頭像小語", message, limits::AVATAR_MESSAGE)?;
        }
        if !self.avatar.is_empty() && !is_upload(&self.avatar) {
            return Err(Error::invalid("頭像必須先上傳到這個網站。"));
        }
        Ok(self)
    }
}

pub fn setting(connection: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    connection.prepare_cached("SELECT value FROM settings WHERE key = ?1")?.query_row([key], |row| row.get(0)).optional()
}

pub fn save_setting(connection: &Connection, key: &str, value: &str, now: i64) -> rusqlite::Result<()> {
    connection
        .execute(
            "INSERT INTO settings (key, value, saved_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value, saved_at = excluded.saved_at",
            (key, value, now),
        )
        .map(drop)
}

fn read<T: DeserializeOwned>(connection: &Connection, key: &str) -> rusqlite::Result<Option<T>> {
    Ok(setting(connection, key)?.and_then(|text| serde_json::from_str(&text).ok()))
}

fn write(connection: &Connection, key: &str, value: &impl Serialize, now: i64) -> rusqlite::Result<()> {
    save_setting(connection, key, &serde_json::to_string(value).unwrap_or_default(), now)
}

pub fn site(connection: &Connection) -> rusqlite::Result<Site> {
    let site: Site = read(connection, "site")?.unwrap_or_default();
    Ok(Site { story: read(connection, "story")?, ..site })
}

pub fn save_site(connection: &Connection, site: &Site, now: i64) -> rusqlite::Result<()> {
    write(connection, "site", site, now)?;
    site.story.iter().try_for_each(|story| write(connection, "story", story, now))
}

/// Sites from before the introduction was code begin with this one. What was there before goes with
/// it as a comment, which only its owner can see.
pub fn begin_story(connection: &Connection, now: i64) -> rusqlite::Result<()> {
    let site = site(connection)?;
    if site.story.is_some() {
        return Ok(());
    }
    let mut story = include_str!("../../assets/introduction.md").to_owned();
    if site != Site::default() {
        let part = |mark: &str, text: &str| if text.trim().is_empty() { String::new() } else { format!("\n{mark}{}\n", text.trim()) };
        let tags: Vec<String> = site.tags.iter().map(|tag| format!("#{tag}")).collect();
        let old = [
            part("# ", &site.introduction.replace('\n', "<br>")),
            part("", &tags.join(" ")),
            part("## ", &site.update_title),
            part("", &site.update_text),
            part("## 關於我\n\n", &site.biography),
        ];
        story.push_str(&format!("\n<!--\n以前的自我介紹，網頁上看不到，不需要就刪掉。\n{}-->\n", old.concat().replace("-->", "-- >")));
    }
    write(connection, "story", &story, now)
}

/// Restore the Chinese heading on sites where the previous release localized it.
pub fn follow_titles(connection: &Connection, now: i64) -> rusqlite::Result<()> {
    if setting(connection, "titles")?.as_deref() != Some("\"ja\"") {
        return Ok(());
    }
    let mut site = site(connection)?;
    if site.update_title == "最近のこと" {
        site.update_title = Site::default().update_title;
        save_site(connection, &site, now)?;
    }
    save_setting(connection, "titles", "\"zh-Hant\"", now)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Friend {
    pub id: String,
    pub name: String,
    pub introduction: String,
    pub url: String,
    pub avatar: String,
    pub crop: Crop,
}

impl Friend {
    pub fn clean(mut self) -> Result<Self> {
        for text in [&mut self.name, &mut self.introduction, &mut self.url, &mut self.avatar] {
            *text = text.trim().replace("\r\n", "\n");
        }
        if self.name.is_empty() {
            return Err(Error::invalid("朋友的名字要填。"));
        }
        too_long("名字", &self.name, limits::NAME)?;
        too_long("介紹", &self.introduction, limits::FRIEND_INTRODUCTION)?;
        too_long("網址", &self.url, limits::URL)?;
        if !web_address(&self.url) {
            return Err(Error::invalid("網址要用 https:// 或 http:// 開頭。"));
        }
        if !self.avatar.is_empty() && !is_upload(&self.avatar) {
            return Err(Error::invalid("頭像必須先上傳到這個網站。"));
        }
        Ok(self)
    }
}

pub fn friends(connection: &Connection) -> rusqlite::Result<Vec<Friend>> {
    let read = |row: &Row| {
        Ok(Friend {
            id: row.get(0)?,
            name: row.get(1)?,
            introduction: row.get(2)?,
            url: row.get(3)?,
            avatar: row.get(4)?,
            crop: Crop::new(row.get(5)?, row.get(6)?, row.get(7)?),
        })
    };
    connection
        .prepare("SELECT id, name, introduction, url, avatar, avatar_x, avatar_y, avatar_scale FROM friends ORDER BY position, id")?
        .query_map([], read)?
        .collect()
}

/// New friends go to the end; existing ones keep their place.
pub fn save_friend(connection: &Connection, friend: &Friend) -> rusqlite::Result<()> {
    connection
        .execute(
            "INSERT INTO friends (id, name, introduction, url, avatar, avatar_x, avatar_y, avatar_scale, position)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, (SELECT COALESCE(MAX(position), 0) + 1 FROM friends))
             ON CONFLICT (id) DO UPDATE SET name = excluded.name, introduction = excluded.introduction, url = excluded.url,
               avatar = excluded.avatar, avatar_x = excluded.avatar_x, avatar_y = excluded.avatar_y, avatar_scale = excluded.avatar_scale",
            rusqlite::params![
                friend.id,
                friend.name,
                friend.introduction,
                friend.url,
                friend.avatar,
                friend.crop.x,
                friend.crop.y,
                friend.crop.scale
            ],
        )
        .map(drop)
}

pub fn delete_friend(connection: &Connection, id: &str) -> rusqlite::Result<bool> {
    connection.execute("DELETE FROM friends WHERE id = ?1", [id]).map(|rows| rows > 0)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub file: String,
    pub file_name: String,
    pub fingerprint: String,
    pub seconds: i64,
    pub created_at: i64,
}

pub fn tracks(connection: &Connection) -> rusqlite::Result<Vec<Track>> {
    let read = |row: &Row| {
        Ok(Track {
            id: row.get(0)?,
            title: row.get(1)?,
            file: row.get(2)?,
            file_name: row.get(3)?,
            fingerprint: row.get(4)?,
            seconds: row.get(5)?,
            created_at: row.get(6)?,
        })
    };
    connection
        .prepare("SELECT id, title, file, file_name, fingerprint, seconds, created_at FROM tracks ORDER BY position, id")?
        .query_map([], read)?
        .collect()
}

pub fn add_track(connection: &Connection, track: &Track) -> rusqlite::Result<()> {
    connection
        .execute(
            "INSERT INTO tracks (id, title, file, file_name, fingerprint, seconds, created_at, position)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, (SELECT COALESCE(MAX(position), 0) + 1 FROM tracks))",
            (&track.id, &track.title, &track.file, &track.file_name, &track.fingerprint, track.seconds, track.created_at),
        )
        .map(drop)
}

pub fn rename_track(connection: &Connection, id: &str, title: &str) -> rusqlite::Result<bool> {
    connection.execute("UPDATE tracks SET title = ?2 WHERE id = ?1", (id, title)).map(|rows| rows > 0)
}

pub fn delete_track(connection: &Connection, id: &str) -> rusqlite::Result<bool> {
    connection.execute("DELETE FROM tracks WHERE id = ?1", [id]).map(|rows| rows > 0)
}

#[derive(Clone, Copy)]
pub enum List {
    Friends,
    Tracks,
}

/// Puts the listed rows in the given order. Rows that are not mentioned go last.
pub fn reorder(connection: &Connection, list: List, ids: &[String]) -> rusqlite::Result<()> {
    let table = match list {
        List::Friends => "friends",
        List::Tracks => "tracks",
    };
    let offset = ids.len() as i64;
    connection
        .execute(&format!("UPDATE {table} SET position = position + ?1 + (SELECT COALESCE(MAX(position), 0) FROM {table})"), [offset])?;
    let mut update = connection.prepare(&format!("UPDATE {table} SET position = ?2 WHERE id = ?1"))?;
    for (position, id) in ids.iter().enumerate() {
        update.execute((id, position as i64))?;
    }
    Ok(())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Upload {
    pub name: String,
    pub mime: String,
    pub original_name: String,
    pub bytes: i64,
    pub width: u32,
    pub height: u32,
    pub animated: bool,
    pub legacy: bool,
    pub created_at: i64,
    /// Nothing shines through this picture for sure. The file says so, not the database.
    pub opaque: bool,
}

pub fn uploads(connection: &Connection) -> rusqlite::Result<HashMap<String, Upload>> {
    let read = |row: &Row| {
        Ok(Upload {
            name: row.get(0)?,
            mime: row.get(1)?,
            original_name: row.get(2)?,
            bytes: row.get(3)?,
            width: row.get(4)?,
            height: row.get(5)?,
            animated: row.get(6)?,
            legacy: row.get(7)?,
            created_at: row.get(8)?,
            opaque: false,
        })
    };
    connection
        .prepare("SELECT name, mime, original_name, bytes, width, height, animated, legacy, created_at FROM uploads")?
        .query_map([], |row| read(row).map(|upload| (upload.name.clone(), upload)))?
        .collect()
}

pub fn add_upload(connection: &Connection, upload: &Upload) -> rusqlite::Result<()> {
    connection
        .prepare_cached(
            "INSERT OR IGNORE INTO uploads (name, mime, original_name, bytes, width, height, animated, legacy, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )?
        .execute((
            &upload.name,
            &upload.mime,
            &upload.original_name,
            upload.bytes,
            upload.width,
            upload.height,
            upload.animated,
            upload.legacy,
            upload.created_at,
        ))
        .map(drop)
}

/// Files uploaded here before `before` that nothing mentions any more: no post, draft, old
/// version, friend, track, profile or wallpaper.
pub fn unused_uploads(connection: &Connection, before: i64) -> rusqlite::Result<Vec<String>> {
    connection
        .prepare(
            "SELECT name FROM uploads WHERE legacy = 0 AND created_at < ?1
               AND NOT EXISTS (SELECT 1 FROM posts WHERE instr(cover || ' ' || document || ' ' || body, uploads.name))
               AND NOT EXISTS (SELECT 1 FROM drafts WHERE instr(data, uploads.name))
               AND NOT EXISTS (SELECT 1 FROM revisions WHERE instr(data, uploads.name))
               AND NOT EXISTS (SELECT 1 FROM settings WHERE instr(value, uploads.name))
               AND NOT EXISTS (SELECT 1 FROM friends WHERE instr(avatar, uploads.name))
               AND NOT EXISTS (SELECT 1 FROM tracks WHERE instr(file, uploads.name))",
        )?
        .query_map([before], |row| row.get(0))?
        .collect()
}

pub fn forget_upload(connection: &Connection, name: &str) -> rusqlite::Result<()> {
    connection.execute("DELETE FROM uploads WHERE name = ?1", [name]).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn friend(id: &str) -> Friend {
        Friend {
            id: id.into(),
            name: id.into(),
            introduction: String::new(),
            url: "https://example.com".into(),
            avatar: String::new(),
            crop: Crop::default(),
        }
    }

    #[test]
    fn the_title_of_the_news_follows_once() {
        let db = crate::testing::database();
        let title = |c: &Connection| site(c).map(|site| site.update_title);
        let write = |c: &Connection, title: &str| save_site(c, &Site { update_title: title.into(), ..Site::default() }, 1);
        db.write_now(|c| {
            write(c, "最近のこと")?;
            follow_titles(c, 1)?;
            assert_eq!(title(c)?, "最近のこと", "only revise sites that ran the previous migration");
            save_setting(c, "titles", "\"ja\"", 1)?;
            follow_titles(c, 2)?;
            assert_eq!(title(c)?, "最近在做什麼");
            write(c, "最近のこと")?;
            follow_titles(c, 3)?;
            assert_eq!(title(c)?, "最近のこと", "whoever writes it again means it");
            Ok(())
        })
        .unwrap();
        let db = crate::testing::database();
        db.write_now(|c| {
            save_setting(c, "titles", "\"ja\"", 1)?;
            write(c, "這個月")?;
            follow_titles(c, 2)?;
            assert_eq!(title(c)?, "這個月");
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn the_introduction_becomes_code_once() {
        let begun = |before: Option<Site>| {
            let db = crate::testing::database();
            db.write_now(|c| {
                c.execute("DELETE FROM settings WHERE key = 'story'", [])?;
                before.iter().try_for_each(|site| save_site(c, site, 1))?;
                begin_story(c, 2)?;
                site(c)
            })
            .unwrap()
        };
        let new = begun(None);
        assert!(new.story().starts_with("# ") && !new.story().contains("<!--"));
        let old =
            Site {
                introduction: "一\n二".into(), tags: vec!["a".into(), "b".into()], biography: "甲 --> 乙".into(), ..Site::default()
            };
        let after = begun(Some(old.clone()));
        assert!(after.story().starts_with(new.story()), "{}", after.story());
        let kept = &after.story()[new.story().len()..];
        assert!(kept.contains("\n# 一<br>二\n\n#a #b\n") && kept.contains("## 關於我\n\n甲 -- > 乙\n-->\n"), "{kept}");
        assert_eq!((&after.biography, &after.introduction), (&old.biography, &old.introduction), "the version before still finds them");
        for own in ["", "# 自己寫的"] {
            assert_eq!(begun(Some(Site { story: Some(own.into()), ..old.clone() })).story(), own);
        }
    }

    #[test]
    fn friends_keep_the_chosen_order() {
        let db = crate::testing::database();
        db.write_now(|c| {
            for id in ["a", "b", "c", "d"] {
                save_friend(c, &friend(id))?;
            }
            reorder(c, List::Friends, &["c".into(), "a".into()])?;
            let order = |c: &Connection| friends(c).map(|all| all.into_iter().map(|f| f.id).collect::<String>());
            assert_eq!(order(c)?, "cabd");
            save_friend(c, &Friend { name: "新名字".into(), ..friend("a") })?;
            save_friend(c, &friend("e"))?;
            assert_eq!(order(c)?, "cabde");
            assert!(delete_friend(c, "a")? && !delete_friend(c, "a")?);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn upload_names() {
        assert_eq!(upload_name("/uploads/e485c11b3eaaf1b183f1c4f8c8c4f4ef"), Some("e485c11b3eaaf1b183f1c4f8c8c4f4ef"));
        for bad in ["/uploads/", "/uploads/../x", "/uploads/a/b", "/uploads/.env", "uploads/a", "https://x/uploads/a", "/uploads/a?b"] {
            assert_eq!(upload_name(bad), None, "{bad}");
        }
    }

    #[test]
    fn finds_unused_uploads() {
        let db = crate::testing::database();
        db.write_now(|c| {
            for (name, legacy) in
                [("used.webp", false), ("wall.webp", false), ("old.webp", false), ("legacy.webp", true), ("music.mp3", false)]
            {
                add_upload(c, &Upload { name: name.into(), mime: "x".into(), legacy, created_at: 1, ..Upload::default() })?;
            }
            save_site(c, &Site { avatar: "/uploads/used.webp".into(), ..Site::default() }, 1)?;
            save_setting(c, "wallpaper", r#"{"computer":{"url":"/uploads/wall.webp"}}"#, 1)?;
            add_track(
                c,
                &Track {
                    id: "t".into(),
                    title: "t".into(),
                    file: "/uploads/music.mp3".into(),
                    file_name: String::new(),
                    fingerprint: String::new(),
                    seconds: 1,
                    created_at: 1,
                },
            )?;
            assert_eq!(unused_uploads(c, 2)?, ["old.webp"]);
            assert!(unused_uploads(c, 1)?.is_empty(), "recent uploads are left alone");
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn checks_the_profile() {
        assert!(Site::default().clean().is_ok());
        assert!(Site { name: " ".into(), ..Site::default() }.clean().is_err());
        let social = |url: &str| Site { socials: vec![Social { name: "x".into(), url: url.into() }], ..Site::default() }.clean();
        assert!(social("mailto:a@example.com").is_ok() && social("javascript:x").is_err());
        assert!(friend("a").clean().is_ok());
        assert!(Friend { url: "example.com".into(), ..friend("a") }.clean().is_err());
    }
}
