//! What every request can reach: settings, database, and the content kept in memory.

use crate::config::Config;
use crate::db::{self, Db, content, guestbook, visits};
use crate::error::{Error, Result};
use crate::faces::Faces;
use crate::geo::Geo;
use crate::http::limits::Limits;
use crate::http::packed::Packed;
use crate::library::{Library, Signer};
use crate::media::pictures::Variant;
use crate::wallpaper;
use baihu_core::time::{MINUTE, local_day};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use tokio::sync::Semaphore;

pub struct App {
    pub config: Config,
    pub db: Db,
    pub geo: Geo,
    pub faces: Faces,
    pub limits: Limits,
    pub signer: Signer,
    /// Mixed into the visitor's address before it is stored next to a reaction.
    pub secret: String,
    pub presence: Presence,
    pub views: Views,
    pub packed: Packed,
    /// When this process started.
    pub awake_since: i64,
    library: RwLock<Arc<Library>>,
    drawing: Semaphore,
}

impl App {
    pub fn open(config: Config, db: Db) -> Result<Self> {
        let secret = db.write_now(|c| db::secret(c))?;
        let signer = Signer::new(&secret);
        wallpaper::adopt(&config, &db)?;
        db.write_now(|c| content::follow_titles(c, crate::now()).and_then(|()| content::begin_story(c, crate::now())))?;
        let library = Library::load(&db, &signer, &config)?;
        let views = Views::default();
        db.read_now(|c| {
            let now = crate::now();
            views.set(now, visits::today(c, now)?, visits::total(c)?);
            Ok(())
        })?;
        Ok(Self {
            geo: Geo::new(config.geoip.clone()),
            faces: Faces::open(config.cache().join("face")),
            library: RwLock::new(Arc::new(library)),
            limits: Limits::default(),
            presence: Presence::default(),
            packed: Packed::default(),
            awake_since: crate::now(),
            drawing: Semaphore::new(2),
            config,
            db,
            signer,
            secret,
            views,
        })
    }

    pub fn library(&self) -> Arc<Library> {
        self.library.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// GitHub Apps, whose ids start with `Iv`, can be private. Then only their owner can sign in, and
    /// everybody else gets a 404 from GitHub. Guests with two accounts show that this one is public.
    pub fn github_may_be_private(&self) -> bool {
        self.config.github.as_ref().is_some_and(|github| github.client_id.starts_with("Iv"))
            && self.db.read_now(|c| guestbook::accounts(c, crate::now())).is_ok_and(|accounts| accounts.len() < 2)
    }

    /// Has to be called after anything public was written.
    pub async fn refresh(self: &Arc<Self>) -> Result<Arc<Library>> {
        let app = self.clone();
        tokio::task::spawn_blocking(move || app.refresh_now()).await.map_err(Error::internal)?
    }

    /// The same, for work that is not done while somebody waits.
    pub fn refresh_now(&self) -> Result<Arc<Library>> {
        let library = Arc::new(Library::load(&self.db, &self.signer, &self.config)?);
        *self.library.write().unwrap_or_else(PoisonError::into_inner) = library.clone();
        Ok(library)
    }

    /// A smaller version of an uploaded picture.
    pub async fn picture(&self, name: &str, variant: Variant) -> Result<Vec<u8>> {
        let source = self.config.uploads.join(name);
        let cache = PathBuf::from("img").join(name).join(variant.key());
        self.cached(cache, move || variant.render(&std::fs::read(&source).map_err(|_| Error::not_found())?)).await
    }

    /// Returns a file from the cache, making it first when it is not there or was left empty by a
    /// power cut. Only two are made at the same time, so a page full of new pictures cannot take
    /// all the memory.
    pub async fn cached(&self, name: PathBuf, make: impl FnOnce() -> Result<Vec<u8>> + Send + 'static) -> Result<Vec<u8>> {
        let path = self.config.cache().join(name);
        let kept = async || tokio::fs::read(&path).await.ok().filter(|bytes| !bytes.is_empty());
        if let Some(bytes) = kept().await {
            return Ok(bytes);
        }
        let _permit = self.drawing.acquire().await.map_err(Error::internal)?;
        if let Some(bytes) = kept().await {
            return Ok(bytes);
        }
        let bytes = tokio::task::spawn_blocking(make).await.map_err(Error::internal)??;
        if let Some(directory) = path.parent() {
            tokio::fs::create_dir_all(directory).await?;
        }
        let part = path.with_extension(format!("{}.part", uuid::Uuid::new_v4()));
        tokio::fs::write(&part, &bytes).await?;
        tokio::fs::rename(&part, &path).await?;
        Ok(bytes)
    }
}

/// Views today and in total, so pages can show them without asking the database.
#[derive(Default)]
pub struct Views(Mutex<(i64, i64, i64)>);

impl Views {
    pub fn set(&self, now: i64, today: i64, total: i64) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = (local_day(now), today, total);
    }

    pub fn add(&self, now: i64) {
        let mut views = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if views.0 != local_day(now) {
            (views.0, views.1) = (local_day(now), 0);
        }
        views.1 += 1;
        views.2 += 1;
    }

    /// Today's views and all views ever.
    pub fn get(&self, now: i64) -> (i64, i64) {
        let views = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        (if views.0 == local_day(now) { views.1 } else { 0 }, views.2)
    }
}

/// Open tabs send a sign of life every half minute.
#[derive(Default)]
pub struct Presence(Mutex<HashMap<String, i64>>);

impl Presence {
    const MOST: usize = 5_000;
    const LASTS: i64 = MINUTE + 10_000;

    pub fn seen(&self, session: &str, now: i64) {
        let mut tabs = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        tabs.retain(|_, seen| now - *seen <= Self::LASTS);
        if tabs.len() < Self::MOST || tabs.contains_key(session) {
            tabs.insert(session.to_owned(), now);
        }
    }

    pub fn count(&self, now: i64) -> usize {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).values().filter(|seen| now - **seen <= Self::LASTS).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use baihu_core::time::DAY;

    #[test]
    fn github_apps_may_be_private() {
        let site = |id| crate::testing::site_with(&[("GITHUB_CLIENT_ID", id), ("GITHUB_CLIENT_SECRET", "the-secret")]);
        assert!(!crate::testing::site().app.github_may_be_private(), "nobody signs in");
        assert!(!site("Ov23li0").app.github_may_be_private(), "an OAuth App is open to everybody");
        let site = site("Iv23li0");
        for (id, github, private) in [("1", "", true), ("2", "owner", true), ("3", "owner", true), ("4", "octocat", false)] {
            let write = "INSERT INTO guestbook (id, name, message, mood, created_at, github) VALUES (?1, 'a', 'b', 'wave', 0, ?2)";
            site.app.db.write_now(|c| c.execute(write, [id, github])).unwrap();
            assert_eq!(site.app.github_may_be_private(), private, "{id} {github}");
        }
    }

    #[test]
    fn tabs_fade_away() {
        let presence = Presence::default();
        presence.seen("a", 0);
        presence.seen("b", 40_000);
        assert_eq!((presence.count(40_000), presence.count(80_000)), (2, 1));
    }

    #[test]
    fn views_start_again_every_day() {
        let views = Views::default();
        views.set(0, 5, 100);
        views.add(1);
        assert_eq!(views.get(2), (6, 101));
        assert_eq!(views.get(DAY), (0, 101));
        views.add(DAY);
        assert_eq!(views.get(DAY), (1, 102));
    }
}
