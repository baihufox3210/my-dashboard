//! Backups, sessions and deleted posts.

use super::super::files::attachment;
use super::super::form::Sent;
use super::super::session::Admin;
use super::super::site::view;
use super::super::visitor::Visitor;
use super::back;
use crate::app::App;
use crate::db::{self, posts, visits};
use crate::error::{Error, Result};
use crate::jobs::{backup_name, is_backup};
use crate::pages::admin::system::{Backup, Facts, system};
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Response};
use maud::Html;
use std::sync::Arc;
use std::time::UNIX_EPOCH;

fn backups(app: &App) -> Vec<Backup> {
    let Ok(entries) = std::fs::read_dir(app.config.backups()) else { return Vec::new() };
    let mut backups: Vec<Backup> = entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name().into_string().ok().filter(|name| is_backup(name))?;
            let about = entry.metadata().ok()?;
            let made = about.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis() as i64;
            Some(Backup { name, bytes: about.len() as i64, made })
        })
        .collect();
    backups.sort_by(|a, b| b.name.cmp(&a.name));
    backups
}

pub async fn page(State(app): State<Arc<App>>, admin: Admin, visitor: Visitor) -> Result<Html> {
    let (sessions, deleted, activity) =
        app.db.read(|c| Ok((visits::sessions(c, crate::now())?, posts::deleted(c)?, db::activity(c, 30)?))).await?;
    let facts = Facts {
        sessions,
        token: admin.token,
        backups: backups(&app),
        deleted,
        activity,
        database: std::fs::metadata(app.config.database()).map_or(0, |about| about.len() as i64),
    };
    Ok(system(&view(app, visitor).await?, &facts))
}

pub async fn end_sessions(State(app): State<Arc<App>>, admin: Admin, sent: Sent) -> Result<Response> {
    if sent.get("do") == Some("others") {
        app.db.write(move |c| visits::end_other_sessions(c, &admin.token)).await?;
    } else {
        let token = sent.text("token");
        app.db.write(move |c| visits::end_session(c, &token)).await?;
    }
    Ok(back("/admin/system", "ended"))
}

pub async fn back_up(State(app): State<Arc<App>>) -> Result<Response> {
    let target = backup_name(&app.config, crate::now());
    let shared = app.clone();
    tokio::task::spawn_blocking(move || shared.db.copy_to(&target)).await.map_err(Error::internal)??;
    Ok(back("/admin/system", "backup"))
}

pub async fn download(State(app): State<Arc<App>>, Path(name): Path<String>) -> Result<Response> {
    if !is_backup(&name) {
        return Err(Error::not_found());
    }
    let bytes = tokio::fs::read(app.config.backups().join(&name)).await.map_err(|_| Error::not_found())?;
    Ok(attachment(bytes, &name).into_response())
}

pub async fn restore(State(app): State<Arc<App>>, Path(revision): Path<i64>) -> Result<Response> {
    let found = app
        .db
        .write(move |c| {
            let Some(revision) = posts::deleted(c)?.into_iter().find(|other| other.id == revision) else { return Ok(None) };
            posts::restore(c, &revision, crate::now())?;
            Ok(Some(revision.post_id))
        })
        .await?;
    let id = found.ok_or_else(|| Error::new(axum::http::StatusCode::NOT_FOUND, "找不到這篇，可能已經找回來了。"))?;
    Ok(back(&format!("/admin/edit/{id}"), "restored"))
}
