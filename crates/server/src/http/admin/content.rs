//! Messages, friends, songs, the profile and the wallpaper.

use super::super::form::{Sent, SentFile};
use super::super::site::view;
use super::super::visitor::Visitor;
use super::{back, done};
use crate::app::App;
use crate::db::content::{self, Friend, List, Site, Social, Track};
use crate::db::guestbook as messages;
use crate::db::posts::{split_tags, too_long};
use crate::db::record;
use crate::error::{Error, Result};
use crate::jobs;
use crate::media::audio;
use crate::pages::admin::lists::{self, Refused};
use crate::pages::admin::{guestbook as message_page, profile as profile_page, wallpaper as wallpaper_page};
use crate::uploads::{Expected, keep};
use crate::wallpaper::{self, Device, Wallpaper};
use axum::Json;
use axum::extract::{Path, Query, State};
use axum::response::{IntoResponse, Response};
use baihu_core::crop::{CENTER, Crop};
use baihu_core::limits;
use maud::Html;
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::sync::Arc;
use std::time::Duration;

const MESSAGES_PER_PAGE: i64 = 20;

#[derive(Deserialize)]
pub struct PageQuery {
    page: Option<i64>,
}

pub async fn guestbook(State(app): State<Arc<App>>, visitor: Visitor, Query(query): Query<PageQuery>) -> Result<Html> {
    let number = query.page.unwrap_or(1).clamp(1, 1_000);
    let (entries, total, unanswered) = app
        .db
        .read(move |c| {
            let entries = messages::page(c, (number - 1) * MESSAGES_PER_PAGE, MESSAGES_PER_PAGE)?;
            Ok((entries, messages::count(c)?, messages::unanswered(c)?))
        })
        .await?;
    let pages = (total + MESSAGES_PER_PAGE - 1) / MESSAGES_PER_PAGE;
    Ok(message_page::guestbook(&view(app, visitor).await?, &entries, total, unanswered, number, pages))
}

pub async fn answer(
    State(app): State<Arc<App>>,
    visitor: Visitor,
    Path(id): Path<String>,
    Query(query): Query<PageQuery>,
    sent: Sent,
) -> Result<Response> {
    let path = format!("/admin/guestbook?page={}", query.page.unwrap_or(1).max(1));
    let (key, found) = if sent.get("do") == Some("delete") {
        ("removed", app.db.write(move |c| messages::delete(c, &id)).await?)
    } else {
        let reply = sent.text("reply").trim().replace("\r\n", "\n");
        too_long("回覆", &reply, limits::GUEST_REPLY)?;
        let key = if reply.is_empty() { "unreplied" } else { "replied" };
        (key, app.db.write(move |c| messages::answer(c, &id, &reply, crate::now())).await?)
    };
    if found {
        Ok(done(&visitor, &path, key))
    } else {
        Err(Error::new(axum::http::StatusCode::NOT_FOUND, "這則留言已經不在了。"))
    }
}

/// The address in a picture field: the new file, nothing when it was taken away, or what it was.
async fn picture(app: &Arc<App>, sent: &mut Sent, name: &str) -> Result<String> {
    if let Some(file) = sent.take_file(&format!("{name}_file")) {
        let upload = keep(app, Expected::Picture, &file.name, file.bytes).await?;
        return Ok(format!("/uploads/{}", upload.name));
    }
    Ok(if sent.get(&format!("{name}_remove")) == Some("1") { String::new() } else { sent.text(name) })
}

/// The part of the picture that shows. A picture that came with the form starts in the middle.
fn crop(sent: &Sent, name: &str) -> Crop {
    let new = sent.files.iter().any(|file| file.field == format!("{name}_file"));
    let number = |part: &str, other: f64| sent.get(&format!("{name}_{part}")).and_then(|value| value.parse().ok()).unwrap_or(other);
    if new { CENTER } else { Crop::new(number("x", 50.0), number("y", 50.0), number("scale", 1.0)) }
}

async fn read_friend(app: &Arc<App>, sent: &mut Sent, id: &str) -> (Friend, Option<Error>) {
    let mut friend = Friend {
        id: id.to_owned(),
        name: sent.text("name"),
        introduction: sent.text("introduction"),
        url: sent.text("url"),
        avatar: sent.text("avatar"),
        crop: crop(sent, "avatar"),
    };
    match picture(app, sent, "avatar").await {
        Ok(avatar) => friend.avatar = avatar,
        Err(error) => return (friend, Some(error)),
    }
    match friend.clone().clean() {
        Ok(friend) => (friend, None),
        Err(error) => (friend, Some(error)),
    }
}

pub async fn friends(State(app): State<Arc<App>>, visitor: Visitor) -> Result<Html> {
    Ok(lists::friends(&view(app, visitor).await?, None))
}

async fn save_friend(app: Arc<App>, visitor: Visitor, mut sent: Sent, id: &str) -> Result<Response> {
    let (mut friend, problem) = read_friend(&app, &mut sent, id).await;
    if let Some(problem) = problem {
        if !visitor.wants_page || problem.status.is_server_error() {
            return Err(problem);
        }
        let refused = Refused { friend, problem: problem.message };
        return Ok((problem.status, lists::friends(&view(app, visitor).await?, Some(&refused))).into_response());
    }
    let new = friend.id.is_empty();
    if new {
        friend.id = uuid::Uuid::new_v4().to_string();
    }
    app.db
        .write(move |c| {
            content::save_friend(c, &friend)?;
            record(c, if new { "added" } else { "updated" }, "friend", &friend.name)
        })
        .await?;
    app.refresh().await?;
    Ok(done(&visitor, "/admin/friends", if new { "added" } else { "saved" }))
}

pub async fn add_friend(State(app): State<Arc<App>>, visitor: Visitor, sent: Sent) -> Result<Response> {
    save_friend(app, visitor, sent, "").await
}

pub async fn change_friend(State(app): State<Arc<App>>, visitor: Visitor, Path(id): Path<String>, sent: Sent) -> Result<Response> {
    let library = app.library();
    let friend = library.friends.iter().find(|friend| friend.id == id);
    let friend = friend.ok_or_else(|| Error::new(axum::http::StatusCode::NOT_FOUND, "這位朋友已經不在名單上了。"))?;
    let ids = library.friends.iter().map(|friend| friend.id.clone()).collect();
    match sent.get("do") {
        Some("delete") => {
            let name = friend.name.clone();
            app.db.write(move |c| content::delete_friend(c, &id).and_then(|_| record(c, "deleted", "friend", &name))).await?;
            app.refresh().await?;
            Ok(done(&visitor, "/admin/friends", "removed"))
        }
        Some(way @ ("up" | "down")) => shift(&app, &visitor, List::Friends, ids, &id, way == "up").await,
        _ => save_friend(app, visitor, sent, &id).await,
    }
}

fn list_path(list: List) -> &'static str {
    match list {
        List::Friends => "/admin/friends",
        List::Tracks => "/admin/music",
    }
}

/// Moves one row past its neighbour.
async fn shift(app: &Arc<App>, visitor: &Visitor, list: List, mut ids: Vec<String>, id: &str, up: bool) -> Result<Response> {
    if let Some(at) = ids.iter().position(|other| other == id) {
        let other = if up { at.checked_sub(1) } else { Some(at + 1).filter(|next| *next < ids.len()) };
        if let Some(other) = other {
            ids.swap(at, other);
        }
    }
    app.db.write(move |c| content::reorder(c, list, &ids)).await?;
    app.refresh().await?;
    Ok(done(visitor, list_path(list), "moved"))
}

async fn order(app: Arc<App>, visitor: Visitor, list: List, sent: &Sent) -> Result<Response> {
    let ids: Vec<String> = sent.text("ids").split(',').filter(|id| !id.is_empty()).map(str::to_owned).collect();
    app.db.write(move |c| content::reorder(c, list, &ids)).await?;
    app.refresh().await?;
    Ok(done(&visitor, list_path(list), "moved"))
}

pub async fn order_friends(State(app): State<Arc<App>>, visitor: Visitor, sent: Sent) -> Result<Response> {
    order(app, visitor, List::Friends, &sent).await
}

pub async fn order_songs(State(app): State<Arc<App>>, visitor: Visitor, sent: Sent) -> Result<Response> {
    order(app, visitor, List::Tracks, &sent).await
}

pub async fn music(State(app): State<Arc<App>>, visitor: Visitor) -> Result<Html> {
    Ok(lists::music(&view(app, visitor).await?, ""))
}

/// Adds one song, unless it is there already.
async fn add_song(app: &Arc<App>, file: SentFile) -> Result<Option<Track>> {
    let fingerprint: String = Sha256::digest(&file.bytes).iter().map(|byte| format!("{byte:02x}")).collect();
    let known = fingerprint.clone();
    if app.db.read(move |c| Ok(content::tracks(c)?.iter().any(|track| track.fingerprint == known))).await? {
        return Ok(None);
    }
    let upload = keep(app, Expected::Song, &file.name, file.bytes).await?;
    let path = app.config.uploads.join(&upload.name);
    let (title, seconds) =
        tokio::task::spawn_blocking(move || (audio::title(&path), audio::seconds(&path))).await.map_err(Error::internal)?;
    let named = file.name.rsplit_once('.').map_or(file.name.as_str(), |(name, _)| name).trim().to_owned();
    let title = title.filter(|title| !title.is_empty()).unwrap_or(named);
    let track = Track {
        id: uuid::Uuid::new_v4().to_string(),
        title: title.chars().take(limits::TRACK_TITLE).collect(),
        file: format!("/uploads/{}", upload.name),
        file_name: upload.original_name,
        fingerprint,
        seconds,
        created_at: crate::now(),
    };
    let saved = track.clone();
    app.db.write(move |c| content::add_track(c, &saved).and_then(|()| record(c, "added", "track", &saved.title))).await?;
    Ok(Some(track))
}

pub async fn add_songs(State(app): State<Arc<App>>, visitor: Visitor, sent: Sent) -> Result<Response> {
    if sent.files.is_empty() {
        return Err(Error::invalid("還沒有選檔案。"));
    }
    let (mut added, mut problem) = (0, None);
    for file in sent.files {
        let name = file.name.clone();
        match add_song(&app, file).await {
            Ok(track) => added += usize::from(track.is_some()),
            Err(error) if error.status.is_client_error() => {
                problem = Some(Error { message: format!("{name}：{}", error.message), ..error })
            }
            Err(error) => return Err(error),
        }
    }
    app.refresh().await?;
    match problem {
        Some(problem) if visitor.wants_page => {
            Ok((problem.status, lists::music(&view(app, visitor).await?, &problem.message)).into_response())
        }
        Some(problem) => Err(problem),
        None if visitor.wants_page => Ok(back("/admin/music", if added == 0 { "known" } else { "added" })),
        None => Ok(Json(json!({ "added": added })).into_response()),
    }
}

pub async fn change_song(State(app): State<Arc<App>>, visitor: Visitor, Path(id): Path<String>, sent: Sent) -> Result<Response> {
    let library = app.library();
    let track = library.tracks.iter().find(|track| track.id == id);
    let track = track.ok_or_else(|| Error::new(axum::http::StatusCode::NOT_FOUND, "這首歌已經不在了。"))?;
    let ids = library.tracks.iter().map(|track| track.id.clone()).collect();
    match sent.get("do") {
        Some("delete") => {
            let title = track.title.clone();
            app.db.write(move |c| content::delete_track(c, &id).and_then(|_| record(c, "deleted", "track", &title))).await?;
            app.refresh().await?;
            Ok(done(&visitor, "/admin/music", "removed"))
        }
        Some(way @ ("up" | "down")) => shift(&app, &visitor, List::Tracks, ids, &id, way == "up").await,
        _ => {
            let title = sent.text("title").trim().to_owned();
            if title.is_empty() {
                return Err(Error::invalid("歌名要填。"));
            }
            too_long("歌名", &title, limits::TRACK_TITLE)?;
            app.db.write(move |c| content::rename_track(c, &id, &title)).await?;
            app.refresh().await?;
            Ok(done(&visitor, "/admin/music", "saved"))
        }
    }
}

pub async fn profile(State(app): State<Arc<App>>, visitor: Visitor) -> Result<Html> {
    let library = app.library();
    Ok(profile_page::profile(&view(app, visitor).await?, &library.site, ""))
}

/// How long saving may wait for GitHub.
const PATIENCE: Duration = Duration::from_secs(8);

pub async fn save_profile(State(app): State<Arc<App>>, visitor: Visitor, mut sent: Sent) -> Result<Response> {
    let mut site = Site {
        site_name: sent.text("site_name"),
        name: sent.text("name"),
        introduction: sent.text("introduction"),
        quote: sent.text("quote"),
        avatar: sent.text("avatar"),
        socials: sent.all("social_name").into_iter().zip(sent.all("social_url")).map(|(name, url)| Social { name, url }).collect(),
        tags: split_tags(&sent.text("tags")),
        avatar_messages: sent.text("avatar_messages").lines().map(|line| line.trim().to_owned()).collect(),
        update_title: sent.text("update_title"),
        update_text: sent.text("update_text"),
        story: Some(sent.text("story")),
        ..app.library().site.clone()
    };
    let checked = match picture(&app, &mut sent, "avatar").await {
        Ok(avatar) => {
            site.avatar = avatar;
            site.clone().clean()
        }
        Err(error) => Err(error),
    };
    match checked {
        Ok(site) => {
            app.db.write(move |c| content::save_site(c, &site, crate::now()).and_then(|()| record(c, "updated", "site", ""))).await?;
            app.refresh().await?;
            // Somebody who wrote about another account would like to see it.
            let new = app.library().story.accounts.iter().any(|login| !app.library().accounts.contains_key(&login.to_ascii_lowercase()));
            let shared = app.clone();
            let numbers = tokio::spawn(async move { jobs::numbers(&shared).await });
            if new {
                let _ = tokio::time::timeout(PATIENCE, numbers).await;
            }
            if visitor.wants_page {
                return Ok(done(&visitor, "/admin/profile", "saved"));
            }
            Ok(Json(json!({ "done": "saved", "github": app.library().accounts })).into_response())
        }
        Err(error) if visitor.wants_page && error.status.is_client_error() => {
            Ok((error.status, profile_page::profile(&view(app, visitor).await?, &site, &error.message)).into_response())
        }
        Err(error) => Err(error),
    }
}

#[derive(Deserialize)]
pub struct ScreenQuery {
    screen: Option<String>,
}

fn shown(screen: Option<&str>) -> Device {
    screen.and_then(Device::from_key).unwrap_or(Device::Computer)
}

pub async fn wallpaper(State(app): State<Arc<App>>, visitor: Visitor, Query(query): Query<ScreenQuery>) -> Result<Html> {
    Ok(wallpaper_page::wallpaper(&view(app, visitor).await?, shown(query.screen.as_deref()), ""))
}

pub async fn save_wallpaper(State(app): State<Arc<App>>, visitor: Visitor, mut sent: Sent) -> Result<Response> {
    let shown = shown(sent.get("screen"));
    match read_wallpaper(&app, &mut sent).await {
        Ok(wallpaper) => {
            app.db.write(move |c| wallpaper::save(c, wallpaper.as_ref(), crate::now())).await?;
            app.refresh().await?;
            tokio::spawn(wallpaper::prepare(app));
            Ok(done(&visitor, &format!("/admin/wallpaper?screen={}", shown.key()), "saved"))
        }
        Err(error) if visitor.wants_page && error.status.is_client_error() => {
            Ok((error.status, wallpaper_page::wallpaper(&view(app, visitor).await?, shown, &error.message)).into_response())
        }
        Err(error) => Err(error),
    }
}

async fn read_wallpaper(app: &Arc<App>, sent: &mut Sent) -> Result<Option<Wallpaper>> {
    let mut chosen = [(String::new(), CENTER), (String::new(), CENTER)];
    for device in Device::ALL {
        let crop = crop(sent, device.key());
        chosen[device as usize] = (picture(app, sent, device.key()).await?, crop);
    }
    let (app, colours) = (app.clone(), sent.get("colours") == Some("1"));
    tokio::task::spawn_blocking(move || Wallpaper::new(&app.config, chosen, colours)).await.map_err(Error::internal)?
}
