//! Routes, and what happens around every request.

mod admin;
mod feeds;
mod files;
mod form;
pub mod github;
mod leftover;
pub mod limits;
pub mod packed;
mod session;
mod site;
#[cfg(test)]
mod tests;
pub mod visitor;

use crate::app::App;
use crate::eggs;
use crate::error::Error;
use crate::pages::layout::name_of;
use crate::pages::public;
use axum::Router;
use axum::body::{Body, HttpBody, to_bytes};
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::compression::CompressionLayer;
use tower_http::compression::predicate::{NotForContentType, Predicate, SizeAbove};
use tower_http::timeout::TimeoutLayer;
use visitor::Visitor;

const SECURITY_POLICY: &str = "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; \
    img-src 'self' blob: data:; media-src 'self' blob:; font-src 'self'; connect-src 'self'; form-action 'self'; \
    base-uri 'none'; frame-ancestors 'none'";

/// Long articles in a form are larger than axum's default of 2 MB allows for.
const FORM_BYTES: usize = 4 * 1024 * 1024;

pub fn router(app: Arc<App>) -> Router {
    let compressed = CompressionLayer::new().quality(tower_http::CompressionLevel::Precise(5)).compress_when(
        SizeAbove::new(512)
            .and(NotForContentType::IMAGES)
            .and(NotForContentType::const_new("audio/"))
            .and(NotForContentType::const_new("application/pdf")),
    );
    Router::new()
        .route("/", get(site::home))
        .route("/blog", get(site::articles))
        .route("/blog/post/{id}", get(site::article))
        .route("/b/{code}", get(site::short_article))
        .route("/blog/collections", get(site::collections))
        .route("/blog/collections/{id}", get(site::collection))
        .route("/c/{code}", get(site::short_collection))
        .route("/projects", get(site::projects))
        .route("/projects/{id}", get(site::project))
        .route("/p/{code}", get(site::short_project))
        .route("/friends", get(site::friends))
        .route("/about", get(site::about))
        .route("/guestbook", get(site::guestbook).post(site::send_message))
        .route("/guestbook/github", get(github::start))
        .route("/guestbook/github/back", get(github::back))
        .route("/guestbook/github/in", get(github::sign_in))
        .route("/guestbook/github/out", post(github::sign_out))
        .route("/search", get(site::search))
        .route("/colophon", get(site::colophon))
        .route("/certificate", get(site::certificate))
        .route("/panel", get(site::panel))
        .route("/sky", post(site::choose_sky))
        .route("/react/{id}", post(site::react))
        .route("/api/here", post(site::sign_of_life))
        .route("/login", get(site::sign_in_page).post(site::sign_in))
        .route("/logout", post(session::sign_out))
        .route("/uploads/{name}", get(files::upload))
        .route("/img/{name}/{variant}", get(files::picture))
        .route("/moon/{width}/{name}", get(files::moon_picture))
        .route("/face/{name}", get(files::face))
        .route("/card/site.jpg", get(files::site_card))
        .route("/card/{id}/{version}", get(files::post_card))
        .route("/font/{name}", get(files::font))
        .route("/style/{name}", get(files::style))
        .route("/app/{name}", get(files::app))
        .route("/icon.png", get(files::icon))
        .route("/favicon.png", get(files::favicon))
        .route("/favicon.ico", get(files::favicon))
        .route("/eggs/xkcd-327-bobby-tables.jpg", get(files::comic))
        .route("/eggs/padoru.webp", get(files::padoru))
        .route("/google9c172585145d0cb6.html", get(files::google_verification))
        .route("/.well-known/assetlinks.json", get(files::asset_links))
        .route("/robots.txt", get(feeds::robots))
        .route("/sitemap.xml", get(feeds::sitemap))
        .route("/feed.xml", get(feeds::feed))
        .route("/api/rss.xml", get(feeds::feed))
        .route("/healthz", get(health))
        .merge(admin::routes(&app))
        .fallback(|| async { Error::not_found() })
        .layer(DefaultBodyLimit::max(FORM_BYTES))
        .layer(from_fn_with_state(app.clone(), problems))
        .layer(from_fn_with_state(app.clone(), revalidate))
        .layer(CatchPanicLayer::new())
        .layer(TimeoutLayer::with_status_code(StatusCode::REQUEST_TIMEOUT, Duration::from_secs(120)))
        .layer(from_fn_with_state(app.clone(), around))
        .layer(compressed)
        .with_state(app)
}

/// For `deploy/update.sh`, which has to know whether the new program is the one that answers.
async fn health(State(app): State<Arc<App>>) -> Result<String, Error> {
    app.db.read(|c| c.query_row("SELECT 1", [], |_| Ok(()))).await?;
    Ok(format!("ok {}\n", crate::version()))
}

/// Browsers say where a form was sent from. Anything but this site is refused.
fn foreign(request: &Request, visitor: &Visitor) -> bool {
    if matches!(*request.method(), Method::GET | Method::HEAD | Method::OPTIONS) {
        return false;
    }
    let value = |name| request.headers().get(name).and_then(|value: &HeaderValue| value.to_str().ok());
    let host = |address: &str| address.split("://").nth(1).unwrap_or_default().to_ascii_lowercase();
    match value("origin") {
        Some(origin) => host(origin) != host(&visitor.base) && Some(host(origin)) != value("host").map(str::to_ascii_lowercase),
        None => value("sec-fetch-site").is_some_and(|site| !matches!(site, "same-origin" | "none")),
    }
}

/// Finds out who is asking, refuses forms from other sites, logs, and adds security headers.
async fn around(State(app): State<Arc<App>>, request: Request, next: Next) -> Response {
    let start = Instant::now();
    let mut request = leftover::read_to_the_end(request);
    let visitor = Visitor::read(&app, &request);
    let (method, address, ip) = (request.method().clone(), visitor.address.clone(), visitor.ip);
    let refused = foreign(&request, &visitor);
    request.extensions_mut().insert(visitor);
    let mut response = if refused {
        Error::new(StatusCode::FORBIDDEN, "這個要求不是從這個網站送出的。").into_response()
    } else {
        next.run(request).await
    };
    let headers = response.headers_mut();
    for (name, value) in [
        (header::CONTENT_SECURITY_POLICY, SECURITY_POLICY),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "strict-origin-when-cross-origin"),
        (header::X_FRAME_OPTIONS, "DENY"),
        (header::HeaderName::from_static("permissions-policy"), "camera=(), microphone=(), geolocation=()"),
        (header::HeaderName::from_static("cross-origin-opener-policy"), "same-origin"),
    ] {
        headers.entry(name).or_insert(HeaderValue::from_static(value));
    }
    if app.config.secure() {
        headers.insert(header::STRICT_TRANSPORT_SECURITY, HeaderValue::from_static("max-age=31536000"));
    }
    // Pages depend on cookies and the time of day, so they are always asked for again. Browsers skip
    // that for a tab that is opened again or on the way back, unless `Vary` rules out the copy they
    // have: a page from before an update does not fit the styles and programs of today.
    if !headers.contains_key(header::CACHE_CONTROL) {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-cache"));
        headers.append(header::VARY, HeaderValue::from_static("*"));
    }
    let (status, took) = (response.status().as_u16(), start.elapsed().as_millis());
    if status >= 500 {
        tracing::error!(%method, address, status, took, %ip, "request failed");
    } else {
        tracing::debug!(%method, address, status, took, %ip, "request");
    }
    response
}

/// Turns errors into a page for people and into JSON for scripts.
async fn problems(State(app): State<Arc<App>>, visitor: Visitor, request: Request, next: Next) -> Response {
    let path = request.uri().path().to_owned();
    let get = matches!(*request.method(), Method::GET | Method::HEAD);
    if get && path.len() > 1 && path.ends_with('/') && !path.starts_with("//") {
        let query = request.uri().query().map(|query| format!("?{query}")).unwrap_or_default();
        return Redirect::permanent(&format!("{}{query}", path.trim_end_matches('/'))).into_response();
    }
    let response = next.run(request).await;
    let status = response.status();
    if !status.is_client_error() && !status.is_server_error() {
        return response;
    }
    let message = match response.extensions().get::<Error>() {
        Some(error) => error.message.clone(),
        // Pages that answer with an error status on purpose, such as a failed sign-in.
        None if is_html(&response) => return response,
        None => match status {
            StatusCode::PAYLOAD_TOO_LARGE => "檔案或內容太大了。".to_owned(),
            StatusCode::METHOD_NOT_ALLOWED => "這個網址不能這樣用。".to_owned(),
            StatusCode::REQUEST_TIMEOUT => "等太久了，請再試一次。".to_owned(),
            _ if status.is_client_error() => "送來的資料看不懂。".to_owned(),
            _ => "伺服器出了點問題，請稍後再試一次。".to_owned(),
        },
    };
    if !visitor.wants_page {
        return (status, axum::Json(serde_json::json!({ "error": message }))).into_response();
    }
    let view = match site::view(app, visitor).await {
        Ok(view) => view,
        Err(_) => return (status, message).into_response(),
    };
    let page = if status == StatusCode::NOT_FOUND && eggs::scanner_path(&path) {
        public::trap(&view, &path)
    } else {
        public::problem(&view, status.as_u16(), &message, guess(&path))
    };
    (status, page).into_response()
}

fn is_html(response: &Response) -> bool {
    response.headers().get(header::CONTENT_TYPE).is_some_and(|value| value.as_bytes().starts_with(b"text/html"))
}

/// The page someone probably meant.
fn guess(path: &str) -> Option<(&'static str, &'static str)> {
    const KNOWN: [(&str, &str); 17] = [
        ("blog", "/blog"),
        ("post", "/blog"),
        ("article", "/blog"),
        ("posts", "/blog"),
        ("project", "/projects"),
        ("projects", "/projects"),
        ("work", "/projects"),
        ("portfolio", "/projects"),
        ("friend", "/friends"),
        ("friends", "/friends"),
        ("links", "/friends"),
        ("about", "/about"),
        ("me", "/about"),
        ("guestbook", "/guestbook"),
        ("contact", "/guestbook"),
        ("admin", "/admin"),
        ("search", "/search"),
    ];
    let first = path.trim_matches('/').split('/').next()?.to_lowercase();
    if first.is_empty() {
        return None;
    }
    let (distance, found) = KNOWN.iter().map(|known| (distance(&first, known.0), known)).min_by_key(|(distance, _)| *distance)?;
    (distance <= 2 && distance < found.0.len()).then_some((found.1, name_of(found.1)))
}

/// How many letters have to be changed, added or removed to get from one word to the other.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let next = (corner + usize::from(x != *y)).min(row[j] + 1).min(row[j + 1] + 1);
            corner = std::mem::replace(&mut row[j + 1], next);
        }
    }
    row[b.len()]
}

/// Adds an `ETag` to what is made on request, answers 304 when the browser already has it, and
/// compresses it otherwise.
async fn revalidate(State(app): State<Arc<App>>, visitor: Visitor, request: Request, next: Next) -> Response {
    let known = request.headers().get(header::IF_NONE_MATCH).cloned();
    let get = request.method() == Method::GET;
    let response = next.run(request).await;
    let whole = response.body().size_hint().exact().is_some_and(|size| size < 2 * 1024 * 1024);
    let cached_forever = response.headers().get(header::CACHE_CONTROL).is_some_and(|value| value.as_bytes().ends_with(b"immutable"));
    if !get || response.status() != StatusCode::OK || !whole || cached_forever || response.headers().contains_key(header::SET_COOKIE) {
        return response;
    }
    let (mut parts, body) = response.into_parts();
    let Ok(bytes) = to_bytes(body, usize::MAX).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let hash: String = Sha256::digest(&bytes).iter().take(12).map(|byte| format!("{byte:02x}")).collect();
    // Weak, because compression changes the bytes but not what they mean.
    let tag = format!("W/\"{hash}\"");
    let matches = known.is_some_and(|known| known.to_str().is_ok_and(|known| known.split(',').any(|other| other.trim() == tag)));
    if let Ok(value) = HeaderValue::from_str(&tag) {
        parts.headers.insert(header::ETAG, value);
    }
    if matches {
        parts.status = StatusCode::NOT_MODIFIED;
        parts.headers.remove(header::CONTENT_LENGTH);
        return Response::from_parts(parts, Body::empty());
    }
    let bytes = if visitor.accepts_brotli { app.packed.pack(&hash, &mut parts.headers, bytes) } else { bytes };
    Response::from_parts(parts, Body::from(bytes))
}
