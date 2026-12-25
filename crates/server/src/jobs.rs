//! Work done once a day, and shortly after the start: backups and cleaning up. The pictures of
//! guests, and the numbers that GitHub has about the owner, are looked after every hour.

use crate::app::App;
use crate::config::Config;
use crate::db::{content, guestbook, meta, posts, set_meta, visits};
use crate::error::Result;
use crate::figures;
use crate::http::github;
use crate::media::moon;
use crate::media::pictures::Variant;
use baihu_core::astro::moon_phase;
use baihu_core::time::{DAY, HOUR, day_key, local_day, parse_day_key, taipei};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const BACKUPS_KEPT: usize = 14;
const TRASH_DAYS: i64 = 30;
const LAST_RUN: &str = "cleaned_on";

pub async fn run(app: Arc<App>) {
    moons(&app).await;
    // Give the first visitors after a restart the whole machine.
    tokio::time::sleep(Duration::from_secs(20)).await;
    loop {
        moons(&app).await;
        work(&app, "daily job", daily).await;
        work(&app, "pictures of guests", faces).await;
        numbers(&app).await;
        tokio::time::sleep(Duration::from_millis(HOUR as u64)).await;
    }
}

/// Makes the moons of the next hours, and those of the posts that have no picture, before somebody
/// asks for them.
async fn moons(app: &App) {
    let now = crate::now();
    let soon = [now, now + HOUR, now + 2 * HOUR];
    let library = app.library();
    let posts = library.entries().filter(|entry| entry.post.fields.cover.is_empty()).map(|entry| entry.post.published_at);
    for at in soon.into_iter().chain(posts) {
        for width in [moon::WIDTH / 2, moon::WIDTH] {
            if let Err(error) = moon::kept(app, moon::step(moon_phase(at)), width).await {
                tracing::error!("picture of the moon: {error}");
            }
        }
    }
}

/// Also done when the introduction was saved, which may mention an account that is new here.
pub async fn numbers(app: &Arc<App>) {
    work(app, "numbers from GitHub", |app, now| {
        if figures::renew(&app.db, &app.library().story.accounts, now, github::picture)? {
            app.refresh_now()?;
        }
        Ok(())
    })
    .await;
}

/// One that fails does not keep the others from their work.
async fn work(app: &Arc<App>, name: &str, job: fn(&App, i64) -> Result<()>) {
    let shared = app.clone();
    match tokio::task::spawn_blocking(move || job(&shared, crate::now())).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => tracing::error!("{name}: {error}"),
        Err(error) => tracing::error!("{name} stopped: {error}"),
    }
}

/// `data/backups/2026-12-22-153012.db`
pub fn backup_name(config: &Config, now: i64) -> PathBuf {
    let time = taipei(now);
    config.backups().join(format!("{}-{:02}{:02}{:02}.db", day_key(local_day(now)), time.hour, time.minute, time.second))
}

/// Whether a file name is one of ours.
pub fn is_backup(name: &str) -> bool {
    name.strip_suffix(".db").is_some_and(|name| {
        let (day, time) = (name.get(..10), name.get(10..));
        name.len() == 17
            && day.and_then(parse_day_key).is_some()
            && time.is_some_and(|time| time.starts_with('-') && time[1..].bytes().all(|byte| byte.is_ascii_digit()))
    })
}

/// Messages from before there were pictures get theirs here, too.
fn faces(app: &App, now: i64) -> Result<()> {
    if app.config.github.is_none() {
        return Ok(());
    }
    let accounts = app.db.read_now(|c| guestbook::accounts(c, now))?;
    let fetched = app.faces.renew(&accounts, now, github::picture);
    if fetched > 0 {
        tracing::info!(fetched, "pictures of guests fetched");
    }
    Ok(())
}

fn daily(app: &App, now: i64) -> Result<()> {
    let today = day_key(local_day(now));
    if app.db.read_now(|c| meta(c, LAST_RUN))?.as_deref() == Some(&today) {
        return Ok(());
    }
    app.db.copy_to(&backup_name(&app.config, now))?;
    keep_newest(&app.config.backups(), BACKUPS_KEPT)?;
    let days = app.config.visit_days;
    let visits = app.db.write_now(|c| visits::prune(c, now, days))?;
    let posts = app.db.write_now(|c| posts::purge_deleted(c, now - TRASH_DAYS * DAY))?;
    let files = move_unused(app, now)?;
    empty_trash(&trash(&app.config), local_day(now))?;
    clean_cache(app)?;
    app.db.write_now(|c| {
        set_meta(c, LAST_RUN, &today)?;
        c.execute_batch("PRAGMA optimize")
    })?;
    tracing::info!(visits, posts, files, "daily backup and cleaning done");
    Ok(())
}

/// Deletes the oldest backups. Names sort by date. Files with other names are left alone.
fn keep_newest(directory: &Path, most: usize) -> Result<()> {
    let mut backups: Vec<PathBuf> = std::fs::read_dir(directory)?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.file_name().and_then(|name| name.to_str()).is_some_and(is_backup))
        .collect();
    backups.sort();
    let extra = backups.len().saturating_sub(most);
    for path in &backups[..extra] {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

fn trash(config: &Config) -> PathBuf {
    config.data.join("trash")
}

/// Uploads that nothing has used for a week move to the trash, in a directory for the day.
fn move_unused(app: &App, now: i64) -> Result<usize> {
    let unused = app.db.read_now(|c| content::unused_uploads(c, now - 7 * DAY))?;
    let directory = trash(&app.config).join(day_key(local_day(now)));
    for name in &unused {
        std::fs::create_dir_all(&directory)?;
        match std::fs::rename(app.config.uploads.join(name), directory.join(name)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error.into()),
            _ => app.db.write_now(|c| content::forget_upload(c, name))?,
        };
    }
    Ok(unused.len())
}

fn empty_trash(directory: &Path, today: i64) -> Result<()> {
    let Ok(entries) = std::fs::read_dir(directory) else { return Ok(()) };
    for entry in entries {
        let path = entry?.path();
        let day = path.file_name().and_then(|name| name.to_str()).and_then(parse_day_key);
        if day.is_some_and(|day| today - day > TRASH_DAYS) {
            std::fs::remove_dir_all(path)?;
        }
    }
    Ok(())
}

/// Everything in the cache can be made again, so pictures of files that are gone are dropped, and
/// those that an earlier version of this program made.
fn clean_cache(app: &App) -> Result<()> {
    let library = app.library();
    let old_moons = app.config.cache().join("moon");
    if old_moons.exists() {
        std::fs::remove_dir_all(old_moons)?;
    }
    let Ok(entries) = std::fs::read_dir(app.config.cache().join("img")) else { return Ok(()) };
    for entry in entries {
        let entry = entry?;
        if !entry.file_name().to_str().is_some_and(|name| library.uploads.contains_key(name)) {
            std::fs::remove_dir_all(entry.path())?;
            continue;
        }
        for file in std::fs::read_dir(entry.path())? {
            let path = file?.path();
            if path.file_name().and_then(|name| name.to_str()).and_then(Variant::parse).is_none() {
                std::fs::remove_file(path)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::posts::{Fields, Kind};
    use baihu_core::time::parse_iso;

    #[test]
    fn keeps_the_newest_backups() {
        let directory = crate::testing::directory();
        for name in ["2026-12-01-030000.db", "2026-12-02-030000.db", "2026-12-03-030000.db", "before-the-move.db", "notes.txt"] {
            std::fs::write(directory.join(name), "x").unwrap();
        }
        keep_newest(&directory, 2).unwrap();
        let mut left: Vec<_> =
            std::fs::read_dir(&*directory).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["2026-12-02-030000.db", "2026-12-03-030000.db", "before-the-move.db", "notes.txt"]);
    }

    #[test]
    fn a_day_of_cleaning() {
        let directory = crate::testing::directory();
        let config = Config::from_values(&directory, |_| None).unwrap();
        std::fs::create_dir_all(&config.uploads).unwrap();
        let db = crate::db::Db::open(&config.database()).unwrap();
        let now = parse_iso("2026-12-22T04:00:00Z").unwrap();
        db.write_now(|c| {
            for (name, legacy) in [("used.webp", false), ("unused.webp", false), ("old.webp", true)] {
                std::fs::write(directory.join("public/uploads").join(name), "x").unwrap();
                content::add_upload(
                    c,
                    &content::Upload {
                        name: name.into(),
                        mime: "image/webp".into(),
                        legacy,
                        created_at: now - 9 * DAY,
                        ..Default::default()
                    },
                )?;
            }
            posts::publish(
                c,
                "p",
                Kind::Article,
                Fields { title: "一".into(), body: "![](/uploads/used.webp)".into(), ..Fields::default() },
                now,
            )
        })
        .unwrap();
        let app = App::open(config, db).unwrap();
        let current = format!("data/cache/img/used.webp/{}", Variant { width: 640, frame: None }.key());
        for path in [
            &current,
            "data/cache/img/used.webp/w640.webp",
            "data/cache/img/gone.webp/w640.webp",
            "data/cache/moon/960/110.webp",
            "data/cache/moons/960/110.webp",
        ] {
            std::fs::create_dir_all(directory.join(path).parent().unwrap()).unwrap();
            std::fs::write(directory.join(path), "x").unwrap();
        }
        daily(&app, now).unwrap();
        let exists = |path: &str| directory.join(path).exists();
        assert!(exists(&current) && !exists("data/cache/img/used.webp/w640.webp") && !exists("data/cache/img/gone.webp"));
        assert!(exists("data/cache/moons/960/110.webp") && !exists("data/cache/moon"));
        assert!(exists("data/backups/2026-12-22-120000.db"));
        assert!(exists("public/uploads/used.webp") && exists("public/uploads/old.webp"));
        assert!(!exists("public/uploads/unused.webp") && exists("data/trash/2026-12-22/unused.webp"));
        std::fs::remove_file(directory.join("data/backups/2026-12-22-120000.db")).unwrap();
        daily(&app, now + HOUR).unwrap();
        assert!(!exists("data/backups/2026-12-22-130000.db"), "once a day is enough");
        daily(&app, now + 40 * DAY).unwrap();
        assert!(!exists("data/trash/2026-12-22"));
    }
}
