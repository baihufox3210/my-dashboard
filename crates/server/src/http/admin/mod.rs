//! What the owner can do. Forms answer with a redirect, or with JSON when a script sent them.

mod content;
mod posts;
mod system;
mod visits;

use super::form::Sent;
use super::session::{Admin, guard};
use super::site::view;
use super::visitor::Visitor;
use crate::app::App;
use crate::db::{self, guestbook, posts as saved, visits as counted};
use crate::error::{Error, Result};
use crate::pages::admin::overview::{Facts, overview};
use crate::uploads::{Expected, keep};
use axum::extract::{DefaultBodyLimit, Query, State};
use axum::middleware::from_fn_with_state;
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use maud::Html;
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

/// The largest file allowed, and some room for the rest of the form.
const UPLOAD_BYTES: usize = 34 * 1024 * 1024;

pub fn routes(app: &Arc<App>) -> Router<Arc<App>> {
    Router::new()
        .route("/admin", get(home))
        .route("/admin/posts", get(posts::list))
        .route("/admin/new/{kind}", get(posts::new))
        .route("/admin/edit/{id}", get(posts::edit).post(posts::save))
        .route("/admin/history/{id}", get(posts::history))
        .route("/admin/history/{id}/{revision}", get(posts::old_version).post(posts::revive))
        .route("/admin/upload", post(upload))
        .route("/admin/guestbook", get(content::guestbook))
        .route("/admin/guestbook/{id}", post(content::answer))
        .route("/admin/friends", get(content::friends).post(content::add_friend))
        .route("/admin/friends/order", post(content::order_friends))
        .route("/admin/friends/{id}", post(content::change_friend))
        .route("/admin/music", get(content::music).post(content::add_songs))
        .route("/admin/music/order", post(content::order_songs))
        .route("/admin/music/{id}", post(content::change_song))
        .route("/admin/profile", get(content::profile).post(content::save_profile))
        .route("/admin/wallpaper", get(content::wallpaper).post(content::save_wallpaper))
        .route("/admin/visits", get(visits::report))
        .route("/admin/visits/log", get(visits::log))
        .route("/admin/system", get(system::page))
        .route("/admin/system/sessions", post(system::end_sessions))
        .route("/admin/system/backup", post(system::back_up))
        .route("/admin/system/backup/{name}", get(system::download))
        .route("/admin/system/restore/{revision}", post(system::restore))
        // Addresses of the previous version.
        .route("/blog/new", get(|| async { Redirect::permanent("/admin/new/article") }))
        .route("/blog/edit/{id}", get(posts::old_address))
        .layer(DefaultBodyLimit::max(UPLOAD_BYTES))
        .route_layer(from_fn_with_state(app.clone(), guard))
}

/// Back to a page of the admin, with a word about what happened.
fn back(path: &str, done: &str) -> Response {
    let joint = if path.contains('?') { '&' } else { '?' };
    Redirect::to(&format!("{path}{joint}done={done}")).into_response()
}

/// `back` for people, a short answer for scripts.
fn done(visitor: &Visitor, path: &str, key: &str) -> Response {
    if visitor.wants_page { back(path, key) } else { Json(json!({ "done": key })).into_response() }
}

async fn home(State(app): State<Arc<App>>, visitor: Visitor) -> Result<Html> {
    let now = crate::now();
    let facts = app
        .db
        .read(move |c| {
            let mut waiting = guestbook::page(c, 0, 50)?;
            waiting.retain(|entry| entry.reply.is_empty());
            waiting.truncate(3);
            Ok(Facts {
                drafts: saved::drafts(c)?,
                waiting,
                unanswered: guestbook::unanswered(c)?,
                today: counted::report(c, now, 1)?,
                fortnight: counted::report(c, now, 14)?,
                activity: db::activity(c, 8)?,
            })
        })
        .await?;
    Ok(overview(&view(app, visitor).await?, &facts))
}

#[derive(Deserialize)]
struct UploadQuery {
    kind: String,
}

/// One file, for scripts: answers with its address.
async fn upload(State(app): State<Arc<App>>, _: Admin, Query(query): Query<UploadQuery>, mut sent: Sent) -> Result<Response> {
    let expected = Expected::from_key(&query.kind).ok_or_else(|| Error::invalid("不知道這是什麼檔案。"))?;
    let file = sent.take_file("file").ok_or_else(|| Error::invalid("沒有收到檔案。"))?;
    let upload = keep(&app, expected, &file.name, file.bytes).await?;
    Ok(Json(json!({
        "url": format!("/uploads/{}", upload.name),
        "name": upload.original_name,
        "bytes": upload.bytes,
        "width": upload.width,
        "height": upload.height,
    }))
    .into_response())
}
