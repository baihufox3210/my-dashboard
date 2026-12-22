//! Moves the data of the previous version (JSON files and `analytics.sqlite`) into the database.
//! The old files are only read, never changed, so going back to the old version stays possible.

use crate::config::Config;
use crate::db::content::{self, Friend, Site, Social, Track, Upload};
use crate::db::guestbook::{self, Entry};
use crate::db::posts::{self, Fields, Kind, Post};
use crate::db::visits::{self, Session, Visit};
use crate::db::{Db, meta, secret, set_meta};
use crate::error::{Error, Result};
use crate::media::pictures;
use baihu_core::crop::Crop;
use baihu_core::time::parse_iso;
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::fmt;
use std::path::Path;

const DONE: &str = "imported_at";

#[derive(Debug, Default, PartialEq)]
pub struct Summary {
    pub articles: usize,
    pub projects: usize,
    pub friends: usize,
    pub tracks: usize,
    pub messages: usize,
    pub uploads: usize,
    pub views: i64,
    pub visits: usize,
    pub reactions: usize,
    pub warnings: Vec<String>,
}

impl fmt::Display for Summary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "文章 {} 篇、作品 {} 件、朋友 {} 位、音樂 {} 首、留言 {} 則",
            self.articles, self.projects, self.friends, self.tracks, self.messages
        )?;
        write!(f, "上傳檔案 {} 個、累計瀏覽 {} 次、逐筆造訪 {} 筆、反應 {} 個", self.uploads, self.views, self.visits, self.reactions)?;
        for warning in &self.warnings {
            write!(f, "\n注意：{warning}")?;
        }
        Ok(())
    }
}

pub fn done(db: &Db) -> Result<bool> {
    db.read_now(|c| meta(c, DONE)).map(|value| value.is_some())
}

/// `None` when there is no such file. A file that is there but unreadable stops the import.
fn read(directory: &Path, name: &str) -> Result<Option<Value>> {
    let file = directory.join(name);
    match std::fs::read_to_string(&file) {
        Ok(text) => serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map(Some)
            .map_err(|error| Error::internal(format!("{} 的內容不是正確的 JSON：{error}", file.display()))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Error::internal(format!("讀不到 {}：{error}", file.display()))),
    }
}

fn items(value: Option<Value>) -> Vec<Value> {
    match value {
        Some(Value::Array(items)) => items,
        _ => Vec::new(),
    }
}

fn text(item: &Value, key: &str) -> String {
    item[key].as_str().unwrap_or_default().replace("\r\n", "\n").trim().to_owned()
}

fn words(item: &Value, key: &str) -> Vec<String> {
    let list = item[key].as_array().map(Vec::as_slice).unwrap_or_default();
    list.iter().filter_map(Value::as_str).map(str::trim).filter(|word| !word.is_empty()).map(Into::into).collect()
}

fn time(item: &Value, key: &str) -> Option<i64> {
    parse_iso(item[key].as_str()?)
}

fn crop(item: &Value, position: &str, scale: &str) -> Crop {
    Crop::parse(item[position].as_str().unwrap_or("50% 50%"), item[scale].as_f64().unwrap_or(1.0))
}

/// Old records sometimes hold a full address; the file is on this site either way.
fn upload(item: &Value, key: &str) -> String {
    let address = text(item, key);
    let name = address.rfind("/uploads/").map(|at| address[at..].split(['?', '#']).next().unwrap_or_default());
    name.filter(|url| content::is_upload(url)).unwrap_or_default().to_owned()
}

/// UTF-8 that was once read as Latin-1, as in `æ˜¥æ—¥å½±`.
fn repair(text: String) -> String {
    let bytes: Option<Vec<u8>> = text.chars().map(|c| u8::try_from(u32::from(c)).ok()).collect();
    match bytes.filter(|bytes| bytes.iter().any(|byte| *byte >= 0xc2)).map(String::from_utf8) {
        Some(Ok(repaired)) => repaired,
        _ => text,
    }
}

fn read_site(profile: &Value, settings: &Value) -> Site {
    let fallback = Site::default();
    let or = |value: String, other: String| if value.is_empty() { other } else { value };
    let known = !profile.is_null();
    let socials = profile["socials"]
        .as_array()
        .map(|list| list.iter().map(|item| Social { name: text(item, "name"), url: text(item, "url") }).collect());
    Site {
        site_name: or(text(settings, "siteName"), fallback.site_name),
        name: or(text(profile, "name"), fallback.name),
        introduction: if known { text(profile, "introduction") } else { fallback.introduction },
        quote: if known { text(profile, "quote") } else { fallback.quote },
        avatar: or(upload(profile, "avatarUrl"), upload(settings, "avatarUrl")),
        socials: socials.unwrap_or(fallback.socials),
        tags: words(profile, "tags"),
        avatar_messages: if known { words(profile, "avatarMessages") } else { fallback.avatar_messages },
        update_title: or(text(profile, "updateTitle"), fallback.update_title),
        update_text: if known { text(profile, "updateText") } else { fallback.update_text },
        biography: text(settings, "biography"),
        experience: text(settings, "experience"),
    }
}

fn read_post(item: &Value, kind: Kind) -> std::result::Result<Post, String> {
    let title = text(item, "title");
    let id = text(item, "id");
    if id.is_empty() || title.is_empty() {
        return Err(format!("一筆{}沒有編號或標題，沒有匯入。", kind.label()));
    }
    let published_at = time(item, "publishedAt").ok_or_else(|| format!("「{title}」的發布時間看不懂，沒有匯入。"))?;
    let crop = crop(item, "coverImagePosition", "coverImageScale");
    let fields = Fields {
        title,
        summary: text(item, "summary"),
        body: item[if kind == Kind::Article { "content" } else { "description" }]
            .as_str()
            .unwrap_or_default()
            .replace("\r\n", "\n")
            .trim_end()
            .to_owned(),
        category: text(item, "category"),
        tags: words(item, "tags"),
        cover: upload(item, "coverImage"),
        cover_x: crop.x,
        cover_y: crop.y,
        cover_scale: crop.scale,
        link: text(item, "projectUrl"),
        document: upload(item, "documentUrl"),
        document_name: text(item, "documentName"),
        seo_title: text(item, "seoTitle"),
        seo_description: text(item, "seoDescription"),
        published_at: None,
    };
    Ok(Post { id, kind, fields, published_at, updated_at: time(item, "updatedAt").unwrap_or(published_at) })
}

/// Notes the size and type of every file in the uploads directory.
pub fn scan_uploads(directory: &Path, now: i64) -> Result<Vec<Upload>> {
    let mut found = Vec::new();
    let entries = match std::fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(found),
        Err(error) => return Err(error.into()),
    };
    for entry in entries {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else { continue };
        if !entry.file_type()?.is_file() || !content::valid_name(&name) {
            continue;
        }
        let bytes = std::fs::read(entry.path())?;
        let Some(mime) = pictures::sniff(&bytes) else { continue };
        let shape = pictures::shape(&bytes).unwrap_or_default();
        found.push(Upload {
            name,
            mime: mime.into(),
            bytes: bytes.len() as i64,
            width: shape.width,
            height: shape.height,
            animated: shape.animated,
            legacy: true,
            created_at: now,
            ..Upload::default()
        });
    }
    Ok(found)
}

/// Copies everything in one transaction: either all of it is there afterwards, or nothing changed.
pub fn run(config: &Config, db: &Db) -> Result<Summary> {
    let now = crate::now();
    let data = &config.data;
    let mut summary = Summary::default();
    let profile = read(data, "home-profile.json")?.unwrap_or_default();
    let settings = read(data, "site-settings.json")?.unwrap_or_default();
    let articles = items(read(data, "articles.json")?);
    let projects = items(read(data, "projects.json")?);
    let friends = items(read(data, "friends.json")?);
    let messages = items(read(data, "guestbook.json")?);
    let activity = items(read(data, "admin-activity.json")?);
    let sessions = items(read(data, "admin-sessions.json")?);
    let mut music = items(read(data, "music.json")?);
    music.sort_by_key(|item| item["order"].as_i64().unwrap_or(i64::MAX));
    let uploads = scan_uploads(&config.uploads, now)?;
    let analytics = data.join("analytics.sqlite");
    let analytics = analytics.exists().then(|| Connection::open_with_flags(&analytics, OpenFlags::SQLITE_OPEN_READ_ONLY)).transpose()?;

    db.write_now(|c| {
        content::save_site(c, &read_site(&profile, &settings), now)?;
        if !settings.is_null() {
            content::save_setting(c, "legacy-site", &settings.to_string(), now)?;
        }
        for (list, kind) in [(&articles, Kind::Article), (&projects, Kind::Project)] {
            for item in list {
                match read_post(item, kind) {
                    Ok(post) => {
                        for file in [&post.fields.cover, &post.fields.document] {
                            if let Some(name) = content::upload_name(file).filter(|name| !uploads.iter().any(|upload| upload.name == *name))
                            {
                                summary.warnings.push(format!("「{}」用到的檔案 {name} 不在上傳資料夾裡。", post.fields.title));
                            }
                        }
                        posts::insert(c, &post)?;
                        *(if kind == Kind::Article { &mut summary.articles } else { &mut summary.projects }) += 1;
                    }
                    Err(warning) => summary.warnings.push(warning),
                }
            }
        }
        for item in &friends {
            let friend = Friend {
                id: text(item, "id"),
                name: text(item, "name"),
                introduction: text(item, "introduction"),
                url: text(item, "url"),
                avatar: upload(item, "avatarUrl"),
                crop: crop(item, "avatarPosition", "avatarScale"),
            };
            if friend.id.is_empty() || friend.name.is_empty() {
                summary.warnings.push("一位朋友沒有編號或名字，沒有匯入。".into());
                continue;
            }
            content::save_friend(c, &friend)?;
            summary.friends += 1;
        }
        for item in &music {
            let file = upload(item, "fileUrl");
            let title = repair(text(item, "title"));
            let Some(name) = content::upload_name(&file) else {
                summary.warnings.push(format!("音樂「{title}」沒有檔案，沒有匯入。"));
                continue;
            };
            let seconds = crate::media::audio::seconds(&config.uploads.join(name));
            content::add_track(
                c,
                &Track {
                    id: text(item, "id"),
                    title,
                    file_name: repair(text(item, "fileName")),
                    fingerprint: text(item, "fingerprint"),
                    seconds,
                    created_at: time(item, "createdAt").unwrap_or(now),
                    file,
                },
            )?;
            summary.tracks += 1;
        }
        for item in &messages {
            let entry = Entry {
                id: text(item, "id"),
                name: text(item, "name"),
                message: text(item, "message"),
                mood: text(item, "mood"),
                ip: text(item, "ip"),
                reply: text(item, "reply"),
                replied_at: time(item, "repliedAt"),
                created_at: time(item, "createdAt").unwrap_or(now),
                github: String::new(),
            };
            if entry.id.is_empty() || entry.message.is_empty() {
                summary.warnings.push("一則留言沒有編號或內容，沒有匯入。".into());
                continue;
            }
            guestbook::insert(c, &entry)?;
            summary.messages += 1;
        }
        for item in activity.iter().rev() {
            let subject = match text(item, "type").as_str() {
                "homepage" | "site" => "site".to_owned(),
                other => other.to_owned(),
            };
            c.execute(
                "INSERT INTO activity (at, action, subject, title) VALUES (?1, ?2, ?3, ?4)",
                (time(item, "at").unwrap_or(now), text(item, "action"), subject, text(item, "title")),
            )?;
        }
        for item in &sessions {
            if let (Some(token), Some(expires_at)) =
                (item[0].as_str().filter(|token| token.len() == 64), item[1].as_i64().filter(|at| *at > now))
            {
                visits::add_session(
                    c,
                    &Session { token: token.into(), ip: String::new(), browser: String::new(), created_at: now, expires_at },
                )?;
            }
        }
        for upload in &uploads {
            content::add_upload(c, upload)?;
        }
        summary.uploads = uploads.len();
        if let Some(old) = &analytics {
            copy_analytics(old, c, &mut summary)?;
        }
        set_meta(c, DONE, &now.to_string())
    })?;
    Ok(summary)
}

fn copy_analytics(old: &Connection, new: &Connection, summary: &mut Summary) -> rusqlite::Result<()> {
    let table = |name: &str| {
        old.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1", [name], |row| row.get::<_, i64>(0))
            .map(|n| n > 0)
    };
    if table("analytics_page_views")? {
        let mut insert = new.prepare(
            "INSERT INTO daily_views (day, page, device, post_id, source, views) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT DO UPDATE SET views = views + excluded.views",
        )?;
        let mut statement = old.prepare("SELECT day, page, device, article_id, source, views FROM analytics_page_views")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let views: i64 = row.get(5)?;
            summary.views += views;
            insert.execute((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                views,
            ))?;
        }
    }
    if table("analytics_region_views")? {
        let mut insert = new.prepare("INSERT OR REPLACE INTO daily_regions (day, country, region, views) VALUES (?1, ?2, ?3, ?4)")?;
        let mut statement = old.prepare("SELECT day, country, region, views FROM analytics_region_views")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            insert.execute((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?, row.get::<_, i64>(3)?))?;
        }
    }
    if table("analytics_events")? {
        // Older databases have no `city` column.
        let city = old.prepare("SELECT city FROM analytics_events LIMIT 0").map_or("''", |_| "city");
        let mut statement = old.prepare(&format!(
            "SELECT at, ip, session_id, page, path, article_id, source, referrer, device, browser, os, country, region, {city}, user_agent
             FROM analytics_events ORDER BY id"
        ))?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let Some(at) = parse_iso(&row.get::<_, String>(0)?) else { continue };
            visits::insert(
                new,
                &Visit {
                    id: 0,
                    at,
                    ip: row.get(1)?,
                    session: row.get(2)?,
                    page: row.get(3)?,
                    path: row.get(4)?,
                    post_id: row.get(5)?,
                    source: row.get(6)?,
                    referrer: row.get(7)?,
                    device: row.get(8)?,
                    browser: row.get(9)?,
                    os: row.get(10)?,
                    country: row.get(11)?,
                    region: row.get(12)?,
                    city: row.get(13)?,
                    user_agent: row.get(14)?,
                },
            )?;
            summary.visits += 1;
        }
    }
    if table("storage_metadata")? {
        let total = old.query_row("SELECT value FROM storage_metadata WHERE key = 'lifetime_views'", [], |row| row.get::<_, String>(0));
        summary.views = total.ok().and_then(|value| value.parse().ok()).unwrap_or(summary.views).max(summary.views);
    }
    visits::set_total(new, summary.views)?;
    if table("article_reactions")? {
        let secret = secret(new)?;
        let mut statement = old.prepare("SELECT article_id, reaction, voter, at FROM article_reactions")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let at = parse_iso(&row.get::<_, String>(3)?).unwrap_or(0);
            summary.reactions += new.execute(
                "INSERT OR IGNORE INTO reactions (post_id, kind, voter, at) VALUES (?1, ?2, ?3, ?4)",
                (row.get::<_, String>(0)?, row.get::<_, String>(1)?, visits::voter(&secret, &row.get::<_, String>(2)?), at),
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repairs_titles() {
        let broken: String = "春日影".bytes().map(char::from).collect();
        assert_eq!(repair(broken), "春日影");
        assert_eq!(repair("春日影".into()), "春日影");
        assert_eq!(repair("Café".into()), "Café");
        assert_eq!(repair("plain".into()), "plain");
    }

    #[test]
    fn finds_files_in_old_addresses() {
        let item = serde_json::json!({ "a": "/uploads/x.png", "b": "https://old.example/uploads/y.png?v=2", "c": "https://elsewhere.example/z.png", "d": 5 });
        assert_eq!(["a", "b", "c", "d"].map(|key| upload(&item, key)), ["/uploads/x.png", "/uploads/y.png", "", ""]);
    }

    #[test]
    fn a_broken_file_stops_the_import() {
        let directory = crate::testing::directory();
        std::fs::write(directory.join("articles.json"), "[{").unwrap();
        let config = Config::from_values(&directory, |key| (key == "DATA_DIR").then(|| ".".into())).unwrap();
        let db = crate::testing::database();
        assert!(run(&config, &db).is_err());
        assert!(!done(&db).unwrap());
    }

    #[test]
    fn an_empty_directory_gives_a_fresh_site() {
        let directory = crate::testing::directory();
        let config = Config::from_values(&directory, |_| None).unwrap();
        let db = crate::testing::database();
        assert_eq!(run(&config, &db).unwrap(), Summary::default());
        assert!(done(&db).unwrap());
        assert_eq!(db.read_now(content::site).unwrap(), Site::default());
    }
}
