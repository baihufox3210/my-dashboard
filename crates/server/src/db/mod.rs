//! SQLite in WAL mode: one connection writes, a few read at the same time.

pub mod content;
pub mod guestbook;
pub mod posts;
pub mod visits;

use crate::error::{Error, Result};
use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::sync::Semaphore;

/// Each entry moves the database one version up. Entries are never edited once released.
const MIGRATIONS: &[&str] = &[include_str!("schema.sql"), include_str!("guests.sql"), include_str!("collections.sql")];
const READERS: usize = 4;

#[derive(Clone)]
pub struct Db(Arc<Inner>);

struct Inner {
    path: PathBuf,
    writer: Mutex<Connection>,
    readers: Mutex<Vec<Connection>>,
    permits: Semaphore,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(directory) = path.parent() {
            std::fs::create_dir_all(directory)?;
        }
        let mut writer = Connection::open(path)?;
        writer.execute_batch(
            "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000; PRAGMA secure_delete = ON; PRAGMA temp_store = MEMORY;",
        )?;
        migrate(&mut writer)?;
        restrict(path)?;
        Ok(Self(Arc::new(Inner {
            path: path.into(),
            writer: Mutex::new(writer),
            readers: Mutex::default(),
            permits: Semaphore::new(READERS),
        })))
    }

    fn reader(&self) -> Result<Connection> {
        if let Some(connection) = lock(&self.0.readers).pop() {
            return Ok(connection);
        }
        let connection = Connection::open_with_flags(&self.0.path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        connection.execute_batch("PRAGMA busy_timeout = 5000; PRAGMA temp_store = MEMORY; PRAGMA mmap_size = 134217728;")?;
        Ok(connection)
    }

    pub fn read_now<T>(&self, work: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T> {
        let connection = self.reader()?;
        let result = work(&connection);
        let mut readers = lock(&self.0.readers);
        if readers.len() < READERS {
            readers.push(connection);
        }
        Ok(result?)
    }

    /// Runs `work` in a transaction that is rolled back when it fails.
    pub fn write_now<T>(&self, work: impl FnOnce(&Transaction) -> rusqlite::Result<T>) -> Result<T> {
        let mut connection = lock(&self.0.writer);
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let value = work(&transaction)?;
        transaction.commit()?;
        Ok(value)
    }

    pub async fn read<T: Send + 'static>(&self, work: impl FnOnce(&Connection) -> rusqlite::Result<T> + Send + 'static) -> Result<T> {
        let _permit = self.0.permits.acquire().await.map_err(Error::internal)?;
        let db = self.clone();
        tokio::task::spawn_blocking(move || db.read_now(work)).await.map_err(Error::internal)?
    }

    pub async fn write<T: Send + 'static>(&self, work: impl FnOnce(&Transaction) -> rusqlite::Result<T> + Send + 'static) -> Result<T> {
        let db = self.clone();
        tokio::task::spawn_blocking(move || db.write_now(work)).await.map_err(Error::internal)?
    }

    pub fn copy_to(&self, target: &Path) -> Result<()> {
        copy(&self.0.path, target)
    }
}

/// Writes a consistent, compacted copy of a database that may be in use. Unlike `Db::open`, this
/// leaves a database of an older version as it is.
pub fn copy(source: &Path, target: &Path) -> Result<()> {
    if let Some(directory) = target.parent() {
        std::fs::create_dir_all(directory)?;
    }
    let part = target.with_extension("part");
    let _ = std::fs::remove_file(&part);
    let connection = Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    connection.execute("VACUUM INTO ?1", [part.to_string_lossy()])?;
    restrict(&part)?;
    std::fs::rename(&part, target)?;
    Ok(())
}

/// The database holds visitors' addresses, so only its owner may read it.
#[cfg(unix)]
fn restrict(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(())
}

#[cfg(not(unix))]
fn restrict(_path: &Path) -> Result<()> {
    Ok(())
}

fn migrate(connection: &mut Connection) -> Result<()> {
    let version: usize = connection.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))?.try_into().unwrap_or(0);
    if version > MIGRATIONS.len() {
        return Err(Error::internal(format!("資料庫是比較新的版本（{version}），這個程式只認得到 {}。", MIGRATIONS.len())));
    }
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(version) {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Exclusive)?;
        transaction.execute_batch(sql)?;
        transaction.pragma_update(None, "user_version", index as i64 + 1)?;
        transaction.commit()?;
        tracing::info!(version = index + 1, "database migrated");
    }
    Ok(())
}

pub fn meta(connection: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    connection.prepare_cached("SELECT value FROM meta WHERE key = ?1")?.query_row([key], |row| row.get(0)).optional()
}

pub fn set_meta(connection: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    connection
        .prepare_cached("INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value")?
        .execute([key, value])
        .map(drop)
}

/// A random value made when the database was created. It signs picture addresses.
pub fn secret(connection: &Connection) -> rusqlite::Result<String> {
    if let Some(secret) = meta(connection, "secret")? {
        return Ok(secret);
    }
    let secret = random_token();
    set_meta(connection, "secret", &secret)?;
    Ok(secret)
}

/// 256 random bits in hexadecimal.
pub fn random_token() -> String {
    rand::random::<[u8; 32]>().iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn record(connection: &Connection, action: &str, subject: &str, title: &str) -> rusqlite::Result<()> {
    connection.prepare_cached("INSERT INTO activity (at, action, subject, title) VALUES (?1, ?2, ?3, ?4)")?.execute((
        crate::now(),
        action,
        subject,
        title,
    ))?;
    connection.execute("DELETE FROM activity WHERE id <= (SELECT MAX(id) - 500 FROM activity)", []).map(drop)
}

pub struct Activity {
    pub at: i64,
    pub action: String,
    pub subject: String,
    pub title: String,
}

/// What was changed lately, newest first.
pub fn activity(connection: &Connection, most: i64) -> rusqlite::Result<Vec<Activity>> {
    connection
        .prepare("SELECT at, action, subject, title FROM activity ORDER BY id DESC LIMIT ?1")?
        .query_map([most], |row| Ok(Activity { at: row.get(0)?, action: row.get(1)?, subject: row.get(2)?, title: row.get(3)? }))?
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_migrates_and_copies() {
        let directory = crate::testing::directory();
        let db = Db::open(&directory.join("a.db")).unwrap();
        db.write_now(|c| set_meta(c, "x", "1")).unwrap();
        assert_eq!(db.read_now(|c| meta(c, "x")).unwrap().as_deref(), Some("1"));
        assert!(db.write_now(|c| set_meta(c, "x", "2").and_then(|()| c.execute_batch("nonsense"))).is_err());
        assert_eq!(db.read_now(|c| meta(c, "x")).unwrap().as_deref(), Some("1"), "a failed write is undone");
        db.copy_to(&directory.join("copy/b.db")).unwrap();
        let copy = Db::open(&directory.join("copy/b.db")).unwrap();
        assert_eq!(copy.read_now(|c| meta(c, "x")).unwrap().as_deref(), Some("1"));
        // Opening again does not migrate again.
        drop(db);
        Db::open(&directory.join("a.db")).unwrap();
    }

    #[test]
    fn copying_does_not_upgrade_the_original() {
        let directory = crate::testing::directory();
        let (path, target) = (directory.join("a.db"), directory.join("b.db"));
        Connection::open(&path).unwrap().execute_batch("CREATE TABLE older (x); INSERT INTO older VALUES (7)").unwrap();
        let before = std::fs::read(&path).unwrap();
        copy(&path, &target).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), before);
        let db = Db::open(&target).unwrap();
        assert_eq!(db.read_now(|c| c.query_row("SELECT x FROM older", [], |row| row.get::<_, i64>(0))).unwrap(), 7);
        assert!(db.read_now(|c| meta(c, "x")).unwrap().is_none(), "the copy is upgraded when it is opened");
        assert!(copy(&directory.join("missing.db"), &target).is_err() && !directory.join("missing.db").exists());
    }

    #[test]
    fn posts_and_drafts_survive_the_tables_made_anew() {
        let directory = crate::testing::directory();
        let path = directory.join("a.db");
        let old = Connection::open(&path).unwrap();
        old.execute_batch(MIGRATIONS[0]).unwrap();
        old.execute_batch(MIGRATIONS[1]).unwrap();
        old.execute_batch(
            "INSERT INTO posts (id, kind, title, body, tags, cover, cover_y, seo_title, published_at, updated_at)
               VALUES ('a', 'article', '題', '文', '[\"x\"]', '/uploads/a.png', 20, 'seo', 5, 6);
             INSERT INTO drafts VALUES ('d', 'project', '{\"title\":\"稿\"}', 7);
             PRAGMA user_version = 2;",
        )
        .unwrap();
        drop(old);
        let db = Db::open(&path).unwrap();
        let (post, draft) = db.read_now(|c| Ok((posts::find(c, "a")?.unwrap(), posts::draft(c, "d")?.unwrap()))).unwrap();
        let f = &post.fields;
        assert_eq!(
            (f.title.as_str(), f.body.as_str(), f.cover.as_str(), f.cover_y, f.seo_title.as_str()),
            ("題", "文", "/uploads/a.png", 20.0, "seo")
        );
        assert_eq!((post.published_at, post.updated_at, f.tags.as_slice(), f.members.len()), (5, 6, &["x".to_owned()][..], 0));
        assert_eq!((draft.kind, draft.fields.title.as_str(), draft.saved_at), (posts::Kind::Project, "稿", 7));
    }

    #[test]
    fn refuses_a_newer_database() {
        let directory = crate::testing::directory();
        let path = directory.join("a.db");
        drop(Db::open(&path).unwrap());
        Connection::open(&path).unwrap().pragma_update(None, "user_version", 999).unwrap();
        assert!(Db::open(&path).is_err());
    }
}
