//! Answers for the public pages and the forms on them.

use super::github;
use super::limits::Action;
use super::session::{credentials_match, safe_next, signed_in, start};
use super::visitor::{SKY_COOKIE, Visitor, describe_agent};
use crate::app::App;
use crate::db::guestbook::{self, ANONYMOUS, Entry, Message};
use crate::db::posts::Kind;
use crate::db::visits::{self, Reactions, Visit, voter};
use crate::error::{Error, Result};
use crate::pages::layout::View;
use crate::pages::public::{self, Filter, Typed};
use crate::pages::sign_in;
use axum::Json;
use axum::extract::{Form, Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use baihu_core::limits::REACTIONS;
use baihu_core::sky::Sky;
use baihu_core::time::DAY;
use maud::Html;
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

const MESSAGES_PER_PAGE: i64 = 20;
const MOST_MESSAGES: i64 = 5_000;

pub async fn view(app: Arc<App>, visitor: Visitor) -> Result<View> {
    let admin = signed_in(&app, &visitor).await?;
    Ok(View { library: app.library(), app, visitor, admin, now: crate::now() })
}

pub async fn home(State(app): State<Arc<App>>, visitor: Visitor) -> Result<Html> {
    Ok(public::home(&view(app, visitor).await?))
}

#[derive(Deserialize)]
pub struct FilterQuery {
    category: Option<String>,
    tag: Option<String>,
}

async fn list(app: Arc<App>, visitor: Visitor, kind: Kind, query: FilterQuery) -> Result<Html> {
    let chosen = |value: &'_ Option<String>| value.clone().filter(|value| !value.is_empty());
    let (category, tag) = (chosen(&query.category), chosen(&query.tag));
    Ok(public::posts(&view(app, visitor).await?, kind, &Filter { category: category.as_deref(), tag: tag.as_deref() }))
}

pub async fn articles(State(app): State<Arc<App>>, visitor: Visitor, Query(query): Query<FilterQuery>) -> Result<Html> {
    list(app, visitor, Kind::Article, query).await
}

pub async fn projects(State(app): State<Arc<App>>, visitor: Visitor, Query(query): Query<FilterQuery>) -> Result<Html> {
    list(app, visitor, Kind::Project, query).await
}

pub async fn collections(State(app): State<Arc<App>>, visitor: Visitor, Query(query): Query<FilterQuery>) -> Result<Html> {
    list(app, visitor, Kind::Collection, query).await
}

async fn reading(app: Arc<App>, visitor: Visitor, kind: Kind, id: &str, short: bool) -> Result<Html> {
    let library = app.library();
    let entry = if short { library.find_short(kind, id) } else { library.find(kind, id) }.ok_or_else(Error::not_found)?;
    let (post, voter) = (entry.post.id.clone(), voter(&app.secret, &visitor.ip.to_string()));
    let reactions = app.db.read(move |c| visits::reactions(c, &post, &voter)).await?;
    let view = view(app, visitor).await?;
    Ok(if kind == Kind::Collection { public::collection(&view, entry, &reactions) } else { public::reading(&view, entry, &reactions) })
}

pub async fn article(State(app): State<Arc<App>>, visitor: Visitor, Path(id): Path<String>) -> Result<Html> {
    reading(app, visitor, Kind::Article, &id, false).await
}

pub async fn project(State(app): State<Arc<App>>, visitor: Visitor, Path(id): Path<String>) -> Result<Html> {
    reading(app, visitor, Kind::Project, &id, false).await
}

pub async fn collection(State(app): State<Arc<App>>, visitor: Visitor, Path(id): Path<String>) -> Result<Html> {
    reading(app, visitor, Kind::Collection, &id, false).await
}

/// Shared links show the page itself instead of redirecting: chat apps then read the preview
/// from an address they have never seen, so they cannot show an old one.
pub async fn short_article(State(app): State<Arc<App>>, visitor: Visitor, Path(code): Path<String>) -> Result<Html> {
    reading(app, visitor, Kind::Article, &code, true).await
}

pub async fn short_project(State(app): State<Arc<App>>, visitor: Visitor, Path(code): Path<String>) -> Result<Html> {
    reading(app, visitor, Kind::Project, &code, true).await
}

pub async fn short_collection(State(app): State<Arc<App>>, visitor: Visitor, Path(code): Path<String>) -> Result<Html> {
    reading(app, visitor, Kind::Collection, &code, true).await
}

pub async fn friends(State(app): State<Arc<App>>, visitor: Visitor) -> Result<Html> {
    Ok(public::friends(&view(app, visitor).await?))
}

pub async fn about(State(app): State<Arc<App>>, visitor: Visitor) -> Result<Html> {
    Ok(public::about(&view(app, visitor).await?))
}

pub async fn colophon(State(app): State<Arc<App>>, visitor: Visitor) -> Result<Html> {
    Ok(public::colophon(&view(app, visitor).await?))
}

pub async fn certificate(State(app): State<Arc<App>>, visitor: Visitor) -> Result<Html> {
    Ok(public::certificate(&view(app, visitor).await?))
}

pub async fn panel(State(app): State<Arc<App>>, visitor: Visitor) -> Result<Html> {
    Ok(public::panel(&view(app, visitor).await?))
}

#[derive(Deserialize)]
pub struct SearchQuery {
    #[serde(default)]
    q: String,
}

pub async fn search(State(app): State<Arc<App>>, visitor: Visitor, Query(query): Query<SearchQuery>) -> Result<Html> {
    app.limits.take(Action::Search, visitor.ip, crate::now())?;
    let words: String = query.q.trim().chars().take(100).collect();
    let view = view(app, visitor).await?;
    let hits = view.library.search(&words);
    Ok(public::search(&view, &words, &hits))
}

#[derive(Deserialize)]
pub struct SkyForm {
    sky: String,
}

/// Remembers the chosen sky. The browser code sets the same cookie itself.
pub async fn choose_sky(visitor: Visitor, headers: HeaderMap, Form(form): Form<SkyForm>) -> Response {
    let (value, seconds) = Sky::from_key(&form.sky).map_or(("auto", 0), |sky| (sky.key(), 31_536_000));
    let secure = if visitor.secure() { "; Secure" } else { "" };
    let cookie = format!("{SKY_COOKIE}={value}; Path=/; SameSite=Lax; Max-Age={seconds}{secure}");
    let back =
        headers.get(header::REFERER).and_then(|value| value.to_str().ok()).and_then(|from| from.strip_prefix(&visitor.base)).unwrap_or("/");
    ([(header::SET_COOKIE, cookie)], Redirect::to(if back.starts_with('/') && !back.starts_with("//") { back } else { "/" }))
        .into_response()
}

#[derive(Deserialize)]
pub struct PageQuery {
    page: Option<i64>,
}

async fn guestbook_page(app: Arc<App>, visitor: Visitor, number: i64, typed: &Typed) -> Result<Html> {
    let number = number.clamp(1, 1_000);
    let (entries, total) =
        app.db.read(move |c| Ok((guestbook::page(c, (number - 1) * MESSAGES_PER_PAGE, MESSAGES_PER_PAGE)?, guestbook::count(c)?))).await?;
    let pages = (total + MESSAGES_PER_PAGE - 1) / MESSAGES_PER_PAGE;
    let guest = github::guest(&app, &visitor).await?;
    Ok(public::guestbook(&view(app, visitor).await?, &entries, total, number, pages, guest.as_ref(), typed))
}

pub async fn guestbook(State(app): State<Arc<App>>, visitor: Visitor, Query(query): Query<PageQuery>) -> Result<Html> {
    let sent = visitor.address.ends_with("sent=1");
    guestbook_page(app, visitor, query.page.unwrap_or(1), &Typed { sent, ..Typed::default() }).await
}

#[derive(Deserialize)]
pub struct MessageForm {
    #[serde(default)]
    message: String,
    #[serde(default)]
    mood: String,
    /// Hidden from people, so whoever fills it in is a program.
    #[serde(default)]
    website: String,
}

async fn save_message(app: &App, visitor: &Visitor, form: &MessageForm) -> Result<Entry> {
    let now = crate::now();
    let guest = github::guest(app, visitor).await?;
    let (name, github) = guest.map_or_else(|| (ANONYMOUS.to_owned(), String::new()), |guest| (guest.name, guest.login));
    let message = Message::check(&name, &form.message, &form.mood)?;
    let ip = visitor.ip.to_string();
    let entry = Entry {
        id: uuid::Uuid::new_v4().to_string(),
        name: message.name,
        message: message.message,
        mood: message.mood,
        ip: ip.clone(),
        reply: String::new(),
        replied_at: None,
        created_at: now,
        github,
    };
    if !form.website.is_empty() {
        return Ok(entry);
    }
    app.limits.take(Action::Message, visitor.ip, now)?;
    let saved = entry.clone();
    let accepted = app
        .db
        .write(move |c| {
            if guestbook::repeated(c, &ip, &saved.message, now - DAY)? || guestbook::count(c)? >= MOST_MESSAGES {
                return Ok(false);
            }
            guestbook::insert(c, &saved).map(|()| true)
        })
        .await?;
    if accepted { Ok(entry) } else { Err(Error::invalid("這則留言已經送出過了。")) }
}

pub async fn send_message(State(app): State<Arc<App>>, visitor: Visitor, Form(form): Form<MessageForm>) -> Result<Response> {
    match save_message(&app, &visitor, &form).await {
        Ok(entry) if !visitor.wants_page => Ok(public::message(&entry, &app.faces, crate::now()).into_response()),
        Ok(_) => Ok(Redirect::to("/guestbook?sent=1").into_response()),
        Err(error) if error.status.is_client_error() && visitor.wants_page => {
            let typed = Typed { message: form.message, mood: form.mood, problem: error.message, sent: false };
            Ok((error.status, guestbook_page(app, visitor, 1, &typed).await?).into_response())
        }
        Err(error) => Err(error),
    }
}

#[derive(Deserialize)]
pub struct ReactionForm {
    kind: String,
}

pub async fn react(
    State(app): State<Arc<App>>,
    visitor: Visitor,
    Path(id): Path<String>,
    Form(form): Form<ReactionForm>,
) -> Result<Response> {
    let library = app.library();
    let entry = library.entries().find(|entry| entry.post.id == id).ok_or_else(Error::not_found)?;
    if !REACTIONS.iter().any(|(kind, ..)| *kind == form.kind) {
        return Err(Error::invalid("沒有這種反應。"));
    }
    let now = crate::now();
    app.limits.take(Action::Reaction, visitor.ip, now)?;
    let voter = voter(&app.secret, &visitor.ip.to_string());
    let reactions: Reactions = app.db.write(move |c| visits::toggle_reaction(c, &id, &form.kind, &voter, now)).await?;
    if visitor.wants_page {
        return Ok(Redirect::to(&format!("{}#reactions", entry.path())).into_response());
    }
    Ok(Json(json!({ "counts": reactions.counts, "mine": reactions.mine })).into_response())
}

/// What the browser reports: that a page was opened, and every half minute that it still is.
#[derive(Deserialize)]
pub struct Sign {
    session: String,
    /// Path of the page that was just opened.
    #[serde(default)]
    opened: Option<String>,
    /// Host name of the site the visitor came from.
    #[serde(default)]
    from: String,
}

/// Name of a page in the statistics, and the post it shows. The names are the ones the previous
/// version used, so old and new numbers add up.
fn page_name(app: &App, path: &str) -> Option<(&'static str, String)> {
    let path = path.split(['?', '#']).next().unwrap_or_default().trim_end_matches('/');
    let library = app.library();
    let post = |kind, id: &str| library.find(kind, id).or_else(|| library.find_short(kind, id)).map(|entry| entry.post.id.clone());
    Some(match path {
        "" => ("home", String::new()),
        "/about" => ("about", String::new()),
        "/projects" => ("projects", String::new()),
        "/blog" => ("blog", String::new()),
        "/blog/collections" => ("collections", String::new()),
        "/friends" => ("friends", String::new()),
        "/guestbook" => ("guestbook", String::new()),
        "/colophon" => ("colophon", String::new()),
        "/search" => ("search", String::new()),
        _ => {
            if let Some(id) = path.strip_prefix("/blog/post/").or_else(|| path.strip_prefix("/b/")) {
                ("article", post(Kind::Article, id)?)
            } else if let Some(id) = path.strip_prefix("/blog/collections/").or_else(|| path.strip_prefix("/c/")) {
                ("collection", post(Kind::Collection, id)?)
            } else {
                ("project", post(Kind::Project, path.strip_prefix("/projects/").or_else(|| path.strip_prefix("/p/"))?)?)
            }
        }
    })
}

fn source(app: &App, from: &str) -> &'static str {
    const SEARCH: [&str; 8] = ["google.", "bing.", "duckduckgo.", "yahoo.", "baidu.", "yandex.", "ecosia.", "brave."];
    const SOCIAL: [&str; 16] = [
        "facebook.",
        "instagram.",
        "threads.",
        "twitter.",
        "x.com",
        "t.co",
        "discord",
        "line.me",
        "linkedin.",
        "reddit.",
        "youtube.",
        "ptt.cc",
        "dcard.",
        "plurk.",
        "github.",
        "telegram.",
    ];
    let named = |names: &[&str]| {
        names.iter().any(|name| from == name.trim_end_matches('.') || from.starts_with(name) || from.contains(&format!(".{name}")))
    };
    if from.is_empty() || app.config.site_url.ends_with(&format!("//{from}")) {
        "direct"
    } else if named(&SEARCH) {
        "search"
    } else if named(&SOCIAL) {
        "social"
    } else {
        "referral"
    }
}

pub async fn sign_of_life(State(app): State<Arc<App>>, visitor: Visitor, Json(sign): Json<Sign>) -> Result<Response> {
    let now = crate::now();
    if !(8..=64).contains(&sign.session.len()) || !sign.session.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return Err(Error::invalid("session"));
    }
    if let Some(path) = sign.opened {
        app.limits.take(Action::Visit, visitor.ip, now)?;
        // The owner looking at their own site is not a visitor.
        if let Some((page, post_id)) = page_name(&app, &path)
            && !signed_in(&app, &visitor).await?
        {
            let from = sign.from.to_lowercase();
            let from = if from.len() <= 200 && from.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-')) {
                from
            } else {
                String::new()
            };
            let (browser, os, device) = describe_agent(&visitor.agent);
            let mut visit = Visit {
                at: now,
                ip: visitor.ip.to_string(),
                session: sign.session.clone(),
                page: page.into(),
                path: path.chars().filter(|c| !c.is_control()).take(200).collect(),
                post_id,
                source: source(&app, &from).into(),
                referrer: from,
                device: device.into(),
                browser: browser.into(),
                os: os.into(),
                user_agent: visitor.agent.clone(),
                ..Visit::default()
            };
            let (shared, address, hints) = (app.clone(), visitor.ip, visitor.hints.clone());
            app.db
                .write(move |c| {
                    let place = shared.geo.locate(address, &hints);
                    (visit.country, visit.region, visit.city) = (place.country, place.region, place.city);
                    visits::record(c, &visit)
                })
                .await?;
            app.views.add(now);
        }
    } else {
        app.limits.take(Action::Presence, visitor.ip, now)?;
    }
    app.presence.seen(&sign.session, now);
    Ok(Json(json!({ "today": app.views.get(now).0 })).into_response())
}

#[derive(Deserialize, Default)]
pub struct SignIn {
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    next: String,
}

pub async fn sign_in_page(State(app): State<Arc<App>>, visitor: Visitor, Query(form): Query<SignIn>) -> Result<Response> {
    let view = view(app, visitor).await?;
    if view.admin {
        return Ok(Redirect::to(safe_next(&form.next)).into_response());
    }
    Ok(sign_in::form(&view, "", "", safe_next(&form.next)).into_response())
}

pub async fn sign_in(State(app): State<Arc<App>>, visitor: Visitor, Form(form): Form<SignIn>) -> Result<Response> {
    let now = crate::now();
    app.limits.check(Action::FailedSignIn, visitor.ip, now)?;
    let next = safe_next(&form.next).to_owned();
    if credentials_match(&app, &form.username, &form.password) {
        let cookie = start(&app, &visitor).await?;
        return Ok(([(header::SET_COOKIE, cookie)], Redirect::to(&next)).into_response());
    }
    // Playing with these does not count as a failed sign-in, so it cannot lock the owner out.
    if let Some(egg) = crate::eggs::on_sign_in(&form.username, &form.password) {
        app.limits.take(Action::Egg, visitor.ip, now)?;
        return Ok(match egg {
            crate::eggs::Egg::Panel => Redirect::to("/panel").into_response(),
            crate::eggs::Egg::Injection => {
                let flag = crate::eggs::flag(&app.config.data);
                sign_in::injection(&view(app, visitor).await?, &form.username, &form.password, flag.as_deref()).into_response()
            }
        });
    }
    app.limits.count(Action::FailedSignIn, visitor.ip, now);
    tracing::warn!(ip = %visitor.ip, "failed sign-in");
    let page = sign_in::form(&view(app, visitor).await?, &form.username, "帳號或密碼不對。", &next);
    Ok((StatusCode::UNAUTHORIZED, page).into_response())
}
