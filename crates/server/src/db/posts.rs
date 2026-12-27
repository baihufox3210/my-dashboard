//! Articles, projects and collections of articles: published posts, drafts and earlier versions.

use super::record;
use crate::error::{Error, Result};
use baihu_core::crop::Crop;
use baihu_core::limits;
use rusqlite::{Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const REVISIONS_KEPT: i64 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Article,
    Project,
    /// Several articles under one cover.
    Collection,
}

impl Kind {
    pub fn key(self) -> &'static str {
        match self {
            Self::Article => "article",
            Self::Project => "project",
            Self::Collection => "collection",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "article" => Some(Self::Article),
            "project" => Some(Self::Project),
            "collection" => Some(Self::Collection),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Article => "文章",
            Self::Project => "作品",
            Self::Collection => "書籤",
        }
    }

    pub fn path(self) -> &'static str {
        match self {
            Self::Article => "/blog/post",
            Self::Project => "/projects",
            Self::Collection => "/blog/collections",
        }
    }

    /// Where all of them are listed.
    pub fn list_path(self) -> &'static str {
        match self {
            Self::Article => "/blog",
            other => other.path(),
        }
    }

    /// The first letter of its short links.
    pub fn short(self) -> char {
        match self {
            Self::Article => 'b',
            Self::Project => 'p',
            Self::Collection => 'c',
        }
    }
}

/// What the editor edits. Drafts and revisions store it as JSON.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fields {
    pub title: String,
    pub summary: String,
    pub body: String,
    pub category: String,
    pub tags: Vec<String>,
    pub cover: String,
    pub cover_x: f64,
    pub cover_y: f64,
    pub cover_scale: f64,
    pub link: String,
    pub document: String,
    pub document_name: String,
    pub seo_title: String,
    pub seo_description: String,
    /// Ids of the articles in a collection, in their order. Some may not be published.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<String>,
    /// When a post that was taken offline had been published, so it can return to its place.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published_at: Option<i64>,
}

impl Default for Fields {
    fn default() -> Self {
        let text = String::new;
        Self {
            title: text(),
            summary: text(),
            body: text(),
            category: text(),
            tags: Vec::new(),
            cover: text(),
            cover_x: 50.0,
            cover_y: 50.0,
            cover_scale: 1.0,
            link: text(),
            document: text(),
            document_name: text(),
            seo_title: text(),
            seo_description: text(),
            members: Vec::new(),
            published_at: None,
        }
    }
}

/// Splits on commas of any kind and on line breaks; repeats are dropped.
pub fn split_tags(text: &str) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for tag in text.split([',', '，', '、', '\n']) {
        let tag = tag.trim().trim_start_matches('#').trim();
        if !tag.is_empty() && !tags.iter().any(|other| other.eq_ignore_ascii_case(tag)) {
            tags.push(tag.to_owned());
        }
    }
    tags
}

pub fn web_address(text: &str) -> bool {
    let rest = text.strip_prefix("https://").or_else(|| text.strip_prefix("http://"));
    rest.is_some_and(|rest| {
        !rest.is_empty() && !rest.starts_with(['/', '.']) && !rest.contains(|c: char| c.is_whitespace() || c == '"' || c == '<')
    })
}

pub fn too_long(label: &str, text: &str, limit: usize) -> Result<()> {
    if text.chars().count() > limit { Err(Error::invalid(format!("{label}太長了，最多 {limit} 個字。"))) } else { Ok(()) }
}

impl Fields {
    pub fn crop(&self) -> Crop {
        Crop::new(self.cover_x, self.cover_y, self.cover_scale)
    }

    /// Trims every field and checks its length. Runs for drafts too.
    pub fn clean(mut self) -> Result<Self> {
        for text in [
            &mut self.title,
            &mut self.summary,
            &mut self.category,
            &mut self.cover,
            &mut self.link,
            &mut self.document,
            &mut self.document_name,
            &mut self.seo_title,
            &mut self.seo_description,
        ] {
            *text = text.trim().replace("\r\n", "\n");
        }
        self.body = self.body.replace("\r\n", "\n").trim_end().to_owned();
        let crop = self.crop();
        (self.cover_x, self.cover_y, self.cover_scale) = (crop.x, crop.y, crop.scale);
        too_long("標題", &self.title, limits::TITLE)?;
        too_long("摘要", &self.summary, limits::SUMMARY)?;
        too_long("內文", &self.body, limits::BODY)?;
        too_long("分類", &self.category, limits::CATEGORY)?;
        too_long("連結", &self.link, limits::URL)?;
        too_long("文件名稱", &self.document_name, limits::TITLE)?;
        too_long("搜尋結果標題", &self.seo_title, limits::SEO_TITLE)?;
        too_long("搜尋結果描述", &self.seo_description, limits::SEO_DESCRIPTION)?;
        for tag in &self.tags {
            too_long("標籤", tag, limits::TAG)?;
        }
        if self.tags.len() > limits::TAGS {
            return Err(Error::invalid(format!("標籤最多 {} 個。", limits::TAGS)));
        }
        let mut seen = HashSet::new();
        self.members.retain(|id| seen.insert(id.clone()));
        if self.members.len() > limits::MEMBERS {
            return Err(Error::invalid(format!("一個書籤最多放 {} 篇文章。", limits::MEMBERS)));
        }
        if self.members.iter().any(|id| id.is_empty() || id.len() > limits::ID) {
            return Err(Error::invalid("書籤裡有認不出來的文章。"));
        }
        for file in [&self.cover, &self.document] {
            if !file.is_empty() && !super::content::is_upload(file) {
                return Err(Error::invalid("檔案必須先上傳到這個網站。"));
            }
        }
        Ok(self)
    }

    pub fn check_publishable(&self, kind: Kind) -> Result<()> {
        if self.title.is_empty() {
            return Err(Error::invalid("發布前要先寫標題。"));
        }
        if kind == Kind::Collection {
            if self.members.is_empty() {
                return Err(Error::invalid("發布前要先放進至少一篇文章。"));
            }
        } else if self.body.is_empty() && self.summary.is_empty() {
            return Err(Error::invalid("發布前要先寫內文。"));
        }
        if !self.link.is_empty() && !web_address(&self.link) {
            return Err(Error::invalid("連結要用 https:// 或 http:// 開頭。"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct Post {
    pub id: String,
    pub kind: Kind,
    pub fields: Fields,
    pub published_at: i64,
    pub updated_at: i64,
}

fn read_post(row: &Row) -> rusqlite::Result<Post> {
    let kind: String = row.get("kind")?;
    let tags: String = row.get("tags")?;
    let members: String = row.get("members")?;
    Ok(Post {
        id: row.get("id")?,
        kind: Kind::from_key(&kind).unwrap_or(Kind::Article),
        fields: Fields {
            title: row.get("title")?,
            summary: row.get("summary")?,
            body: row.get("body")?,
            category: row.get("category")?,
            tags: serde_json::from_str(&tags).unwrap_or_default(),
            cover: row.get("cover")?,
            cover_x: row.get("cover_x")?,
            cover_y: row.get("cover_y")?,
            cover_scale: row.get("cover_scale")?,
            link: row.get("link")?,
            document: row.get("document")?,
            document_name: row.get("document_name")?,
            seo_title: row.get("seo_title")?,
            seo_description: row.get("seo_description")?,
            members: serde_json::from_str(&members).unwrap_or_default(),
            published_at: None,
        },
        published_at: row.get("published_at")?,
        updated_at: row.get("updated_at")?,
    })
}

/// Everything published, newest first.
pub fn all(connection: &Connection) -> rusqlite::Result<Vec<Post>> {
    connection.prepare("SELECT * FROM posts ORDER BY published_at DESC, id")?.query_map([], read_post)?.collect()
}

pub fn find(connection: &Connection, id: &str) -> rusqlite::Result<Option<Post>> {
    connection.prepare_cached("SELECT * FROM posts WHERE id = ?1")?.query_row([id], read_post).optional()
}

pub fn insert(connection: &Connection, post: &Post) -> rusqlite::Result<()> {
    let f = &post.fields;
    connection
        .prepare_cached(
            "INSERT INTO posts (id, kind, title, summary, body, category, tags, cover, cover_x, cover_y, cover_scale, link, document,
               document_name, seo_title, seo_description, published_at, updated_at, members)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)
             ON CONFLICT (id) DO UPDATE SET title = excluded.title, summary = excluded.summary, body = excluded.body,
               category = excluded.category, tags = excluded.tags, cover = excluded.cover, cover_x = excluded.cover_x,
               cover_y = excluded.cover_y, cover_scale = excluded.cover_scale, link = excluded.link, document = excluded.document,
               document_name = excluded.document_name, seo_title = excluded.seo_title, seo_description = excluded.seo_description,
               published_at = excluded.published_at, updated_at = excluded.updated_at,
               members = excluded.members",
        )?
        .execute(rusqlite::params![
            post.id,
            post.kind.key(),
            f.title,
            f.summary,
            f.body,
            f.category,
            json(&f.tags),
            f.cover,
            f.cover_x,
            f.cover_y,
            f.cover_scale,
            f.link,
            f.document,
            f.document_name,
            f.seo_title,
            f.seo_description,
            post.published_at,
            post.updated_at,
            json(&f.members),
        ])
        .map(drop)
}

fn json(value: &impl Serialize) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "null".into())
}

pub struct Draft {
    pub id: String,
    pub kind: Kind,
    pub fields: Fields,
    pub saved_at: i64,
    /// Whether this is unpublished work on a post that is already out.
    pub published: bool,
}

fn read_draft(row: &Row) -> rusqlite::Result<Draft> {
    let kind: String = row.get(1)?;
    let data: String = row.get(2)?;
    Ok(Draft {
        id: row.get(0)?,
        kind: Kind::from_key(&kind).unwrap_or(Kind::Article),
        fields: serde_json::from_str(&data).unwrap_or_default(),
        saved_at: row.get(3)?,
        published: row.get(4)?,
    })
}

const DRAFTS: &str = "SELECT id, kind, data, saved_at, EXISTS (SELECT 1 FROM posts WHERE posts.id = drafts.id) FROM drafts";

pub fn drafts(connection: &Connection) -> rusqlite::Result<Vec<Draft>> {
    connection.prepare(&format!("{DRAFTS} ORDER BY saved_at DESC"))?.query_map([], read_draft)?.collect()
}

pub fn draft(connection: &Connection, id: &str) -> rusqlite::Result<Option<Draft>> {
    connection.prepare_cached(&format!("{DRAFTS} WHERE id = ?1"))?.query_row([id], read_draft).optional()
}

pub fn save_draft(connection: &Connection, id: &str, kind: Kind, fields: &Fields, now: i64) -> rusqlite::Result<()> {
    connection
        .prepare_cached(
            "INSERT INTO drafts (id, kind, data, saved_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (id) DO UPDATE SET data = excluded.data, saved_at = excluded.saved_at",
        )?
        .execute((id, kind.key(), json(fields), now))
        .map(drop)
}

pub fn delete_draft(connection: &Connection, id: &str) -> rusqlite::Result<bool> {
    connection.execute("DELETE FROM drafts WHERE id = ?1", [id]).map(|rows| rows > 0)
}

fn keep_revision(connection: &Connection, id: &str, kind: Kind, fields: &Fields, now: i64) -> rusqlite::Result<()> {
    let data = json(&Revision { kind, fields: fields.clone() });
    connection.execute("INSERT INTO revisions (post_id, data, saved_at) VALUES (?1, ?2, ?3)", (id, data, now))?;
    connection
        .execute(
            "DELETE FROM revisions WHERE post_id = ?1 AND id NOT IN (SELECT id FROM revisions WHERE post_id = ?1 ORDER BY id DESC LIMIT ?2)",
            (id, REVISIONS_KEPT),
        )
        .map(drop)
}

/// Puts a post online, or replaces what is online, and closes its draft. The version that was
/// online stays available as a revision.
pub fn publish(connection: &Connection, id: &str, kind: Kind, mut fields: Fields, now: i64) -> rusqlite::Result<Post> {
    let before = find(connection, id)?;
    let first = fields.published_at.take().unwrap_or(now);
    if let Some(before) = before.as_ref().filter(|before| before.fields != fields) {
        keep_revision(connection, id, kind, &before.fields, before.updated_at)?;
    }
    record(connection, if before.is_some() { "updated" } else { "published" }, kind.key(), &fields.title)?;
    let post = Post { id: id.to_owned(), kind, fields, published_at: before.map_or(first, |before| before.published_at), updated_at: now };
    insert(connection, &post)?;
    delete_draft(connection, id)?;
    Ok(post)
}

/// Takes a post offline and keeps it as a draft.
pub fn unpublish(connection: &Connection, id: &str, now: i64) -> rusqlite::Result<bool> {
    let Some(post) = find(connection, id)? else { return Ok(false) };
    let mut fields = draft(connection, id)?.map_or_else(|| post.fields.clone(), |draft| draft.fields);
    fields.published_at = Some(post.published_at);
    save_draft(connection, id, post.kind, &fields, now)?;
    connection.execute("DELETE FROM posts WHERE id = ?1", [id])?;
    record(connection, "unpublished", post.kind.key(), &post.fields.title)?;
    Ok(true)
}

/// Deletes a post and its draft. The last version can be restored from `deleted` for a while.
pub fn delete(connection: &Connection, id: &str, now: i64) -> rusqlite::Result<bool> {
    let post = find(connection, id)?.map(|post| (post.kind, post.fields));
    let Some((kind, fields)) = draft(connection, id)?.map(|draft| (draft.kind, draft.fields)).or(post) else { return Ok(false) };
    if !fields.title.is_empty() || !fields.body.is_empty() {
        keep_revision(connection, id, kind, &fields, now)?;
    }
    connection.execute("DELETE FROM posts WHERE id = ?1", [id])?;
    connection.execute("DELETE FROM reactions WHERE post_id = ?1", [id])?;
    delete_draft(connection, id)?;
    record(connection, "deleted", kind.key(), &fields.title)?;
    Ok(true)
}

#[derive(Serialize, Deserialize)]
struct Revision {
    kind: Kind,
    #[serde(flatten)]
    fields: Fields,
}

pub struct SavedRevision {
    pub id: i64,
    pub post_id: String,
    pub kind: Kind,
    pub fields: Fields,
    pub saved_at: i64,
}

fn read_revision(row: &Row) -> rusqlite::Result<SavedRevision> {
    let data: String = row.get(2)?;
    let revision: Revision = serde_json::from_str(&data).unwrap_or(Revision { kind: Kind::Article, fields: Fields::default() });
    Ok(SavedRevision { id: row.get(0)?, post_id: row.get(1)?, kind: revision.kind, fields: revision.fields, saved_at: row.get(3)? })
}

pub fn revisions(connection: &Connection, post_id: &str) -> rusqlite::Result<Vec<SavedRevision>> {
    connection
        .prepare("SELECT id, post_id, data, saved_at FROM revisions WHERE post_id = ?1 ORDER BY id DESC")?
        .query_map([post_id], read_revision)?
        .collect()
}

pub fn revision(connection: &Connection, id: i64) -> rusqlite::Result<Option<SavedRevision>> {
    connection.prepare("SELECT id, post_id, data, saved_at FROM revisions WHERE id = ?1")?.query_row([id], read_revision).optional()
}

/// Makes an earlier version of a post its draft, and keeps the draft it replaces.
pub fn revive(connection: &Connection, post_id: &str, id: i64, now: i64) -> rusqlite::Result<bool> {
    let Some(old) = revision(connection, id)?.filter(|old| old.post_id == post_id) else { return Ok(false) };
    let mut fields = old.fields;
    if let Some(draft) = draft(connection, post_id)? {
        fields.published_at = draft.fields.published_at;
        keep_revision(connection, post_id, draft.kind, &draft.fields, draft.saved_at)?;
    }
    save_draft(connection, post_id, old.kind, &fields, now)?;
    Ok(true)
}

/// The last version of every post that no longer exists.
pub fn deleted(connection: &Connection) -> rusqlite::Result<Vec<SavedRevision>> {
    connection
        .prepare(
            "SELECT MAX(id), post_id, data, saved_at FROM revisions
             WHERE post_id NOT IN (SELECT id FROM posts) AND post_id NOT IN (SELECT id FROM drafts)
             GROUP BY post_id ORDER BY saved_at DESC",
        )?
        .query_map([], read_revision)?
        .collect()
}

pub fn restore(connection: &Connection, revision: &SavedRevision, now: i64) -> rusqlite::Result<()> {
    save_draft(connection, &revision.post_id, revision.kind, &revision.fields, now)?;
    record(connection, "restored", revision.kind.key(), &revision.fields.title)
}

/// Forgets deleted posts after `before`.
pub fn purge_deleted(connection: &Connection, before: i64) -> rusqlite::Result<usize> {
    connection.execute(
        "DELETE FROM revisions WHERE post_id NOT IN (SELECT id FROM posts) AND post_id NOT IN (SELECT id FROM drafts)
           AND post_id NOT IN (SELECT post_id FROM revisions WHERE saved_at >= ?1)",
        [before],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(title: &str) -> Fields {
        Fields { title: title.into(), body: "內文".into(), ..Fields::default() }
    }

    #[test]
    fn a_post_from_draft_to_restored() {
        let db = crate::testing::database();
        db.write_now(|c| {
            save_draft(c, "a", Kind::Article, &fields("一"), 1)?;
            assert!(all(c)?.is_empty(), "drafts are not public");
            assert!(!draft(c, "a")?.unwrap().published);
            publish(c, "a", Kind::Article, fields("一"), 2)?;
            assert!(draft(c, "a")?.is_none());
            publish(c, "a", Kind::Article, fields("二"), 3)?;
            let post = find(c, "a")?.unwrap();
            assert_eq!((post.published_at, post.updated_at, post.fields.title.as_str()), (2, 3, "二"));
            assert_eq!(revisions(c, "a")?.iter().map(|r| r.fields.title.clone()).collect::<Vec<_>>(), ["一"]);
            assert!(unpublish(c, "a", 4)?);
            assert!(all(c)?.is_empty() && draft(c, "a")?.is_some());
            assert!(delete(c, "a", 5)?);
            let gone = deleted(c)?;
            assert_eq!((gone.len(), gone[0].fields.title.as_str()), (1, "二"));
            restore(c, &gone[0], 6)?;
            assert_eq!(draft(c, "a")?.unwrap().fields.title, "二");
            assert!(deleted(c)?.is_empty());
            assert!(!delete(c, "missing", 7)?);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn old_versions_are_limited_and_purged() {
        let db = crate::testing::database();
        db.write_now(|c| {
            for version in 0..50 {
                publish(c, "a", Kind::Project, fields(&version.to_string()), version)?;
            }
            assert_eq!(revisions(c, "a")?.len() as i64, REVISIONS_KEPT);
            delete(c, "a", 100)?;
            assert_eq!(purge_deleted(c, 100)?, 0);
            assert!(purge_deleted(c, 101)? > 0);
            assert!(deleted(c)?.is_empty());
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn checks_fields() {
        let clean = Fields { title: "  題 ".into(), body: "a\r\nb\n\n".into(), cover_scale: 9.0, ..Fields::default() }.clean().unwrap();
        assert_eq!((clean.title.as_str(), clean.body.as_str(), clean.cover_scale), ("題", "a\nb", 3.0));
        assert!(Fields { title: "字".repeat(201), ..Fields::default() }.clean().is_err());
        assert!(Fields { cover: "https://example.com/x.png".into(), ..Fields::default() }.clean().is_err());
        assert!(Fields { cover: "/uploads/../secret".into(), ..Fields::default() }.clean().is_err());
        assert!(Fields::default().check_publishable(Kind::Article).is_err());
        assert!(Fields { link: "javascript:alert(1)".into(), ..fields("x") }.check_publishable(Kind::Article).is_err());
        let members =
            |ids: &[&str]| Fields { title: "集".into(), members: ids.iter().map(|id| (*id).into()).collect(), ..Fields::default() };
        assert!(members(&[]).check_publishable(Kind::Collection).is_err());
        assert!(members(&["a"]).check_publishable(Kind::Collection).is_ok(), "the articles are enough");
        assert_eq!(members(&["b", "a", "b"]).clean().unwrap().members, ["b", "a"]);
        assert!(members(&[""]).clean().is_err());
        assert_eq!(split_tags("Rust， #rust,特選、 ,FRC"), ["Rust", "特選", "FRC"]);
    }
}
