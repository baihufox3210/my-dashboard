//! Everything that is not a page: uploads, pictures, the moon, fonts and scripts.

use super::visitor::Visitor;
use crate::app::App;
use crate::assets;
use crate::db::content::{upload_name, valid_name};
use crate::error::{Error, Result};
use crate::library::Entry;
use crate::media::font::PACKED;
use crate::media::{card, moon, pictures};
use axum::body::Body;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use baihu_core::astro::moon_phase;
use baihu_core::text::shorten;
use std::path::PathBuf;
use std::sync::Arc;
use tower::ServiceExt;
use tower_http::services::ServeFile;

const FOREVER: &str = "public, max-age=31536000, immutable";
const A_DAY: &str = "public, max-age=86400";
const NEVER: &str = "no-store";

/// Runs in a page whose own program is from another version, and asks for the page again. Once a
/// minute at most, in case something on the way keeps handing out the old one.
const OUTDATED: &str = "if(Date.now()-(sessionStorage.renewed??0)>6e4){sessionStorage.renewed=Date.now();location.reload()}\n";

fn file(bytes: Vec<u8>, mime: &'static str, cache: &'static str) -> Response {
    ([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, cache)], bytes).into_response()
}

/// A file to save instead of show.
pub fn attachment(bytes: Vec<u8>, name: &str) -> Response {
    let disposition = format!("attachment; filename=\"{name}\"");
    ([(header::CONTENT_TYPE, "application/octet-stream".to_owned()), (header::CONTENT_DISPOSITION, disposition)], bytes).into_response()
}

/// Sends brotli data as it is to browsers that can read it. Its name says what is in it, so it can
/// be kept for good. A page from before an update asks for a name that is gone, and what it gets
/// instead must not be kept under that one.
fn packed(visitor: &Visitor, bytes: &[u8], mime: &'static str, current: bool) -> Response {
    let cache = if current { FOREVER } else { NEVER };
    let headers = [(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, cache), (header::VARY, "accept-encoding")];
    if visitor.accepts_brotli {
        (headers, [(header::CONTENT_ENCODING, "br")], bytes.to_vec()).into_response()
    } else {
        (headers, assets::unpack(bytes)).into_response()
    }
}

/// Uploaded files keep their name for good, so browsers never have to ask again.
pub async fn upload(State(app): State<Arc<App>>, Path(name): Path<String>, request: Request) -> Result<Response> {
    if !valid_name(&name) {
        return Err(Error::not_found());
    }
    let known = app.library().uploads.get(&name).map(|upload| upload.mime.clone());
    let served = ServeFile::new(app.config.uploads.join(&name)).oneshot(request).await;
    let mut response = served.unwrap_or_else(|never| match never {}).map(Body::new);
    if response.status() == StatusCode::NOT_FOUND {
        return Err(Error::not_found());
    }
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(FOREVER));
    match known.as_deref().and_then(|mime| HeaderValue::from_str(mime).ok()) {
        Some(mime) => {
            headers.insert(header::CONTENT_TYPE, mime);
        }
        None => {
            headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
            headers.insert(header::CONTENT_DISPOSITION, HeaderValue::from_static("attachment"));
        }
    }
    Ok(response)
}

pub async fn picture(State(app): State<Arc<App>>, Path((name, variant)): Path<(String, String)>) -> Result<Response> {
    let known = valid_name(&name).then(|| app.signer.check(&name, &variant)).flatten().ok_or_else(Error::not_found)?;
    let bytes = app.picture(&name, known).await?;
    let mime = pictures::sniff(&bytes).ok_or_else(|| Error::internal("a smaller version of a picture is broken"))?;
    Ok(file(bytes, mime, FOREVER))
}

pub async fn moon_picture(State(app): State<Arc<App>>, Path((width, name)): Path<(String, String)>) -> Result<Response> {
    let width = [moon::WIDTH / 2, moon::WIDTH].into_iter().find(|known| known.to_string() == width);
    let step = name.strip_suffix(".webp").and_then(|step| step.parse().ok()).filter(|step: &u32| *step < moon::STEPS);
    let (width, step) = width.zip(step).ok_or_else(Error::not_found)?;
    let made = PathBuf::from("moon").join(width.to_string()).join(format!("{step}.webp"));
    let bytes = app.cached(made, move || moon::webp(step, width)).await?;
    Ok(file(bytes, "image/webp", FOREVER))
}

/// The picture of a guest who signed in with GitHub.
pub async fn face(State(app): State<Arc<App>>, Path(name): Path<String>) -> Result<Response> {
    let path = app.faces.path(&name).ok_or_else(Error::not_found)?;
    let bytes = tokio::fs::read(path).await.map_err(|_| Error::not_found())?;
    let mime = pictures::sniff(&bytes).ok_or_else(|| Error::internal("the picture of a guest is broken"))?;
    Ok(file(bytes, mime, FOREVER))
}

/// The preview picture of a post. Old addresses keep working and show the current picture.
pub async fn post_card(State(app): State<Arc<App>>, Path((id, _version)): Path<(String, String)>) -> Result<Response> {
    let library = app.library();
    let entry = library.entries().find(|entry| entry.post.id == id).ok_or_else(Error::not_found)?;
    let address = library.card_address(entry);
    let version = address.rsplit('/').next().unwrap_or_default();
    let bytes = app.cached(PathBuf::from("card").join(format!("{}-{version}", entry.short_id())), card_maker(&app, entry)).await?;
    Ok(file(bytes, "image/jpeg", A_DAY))
}

fn card_maker(app: &App, entry: &Entry) -> impl FnOnce() -> Result<Vec<u8>> + Send + 'static {
    let f = &entry.post.fields;
    let cover = entry.cover().and_then(upload_name).map(|name| app.config.uploads.join(name));
    let (title, crop, phase) = (shorten(&f.title, 60), f.crop(), moon_phase(entry.post.published_at));
    let site = app.library().site.site_name.clone();
    move || {
        // A cover that cannot be read should not leave the post without a preview.
        let from_cover = cover.and_then(|path| std::fs::read(path).ok()).and_then(|bytes| card::from_cover(&bytes, crop).ok());
        from_cover.map_or_else(|| card::from_title(&title, &site, phase), Ok)
    }
}

/// Shown for pages that are not a post: the owner's picture, or the site's icon.
pub async fn site_card(State(app): State<Arc<App>>) -> Result<Response> {
    let library = app.library();
    let name = upload_name(&library.site.avatar);
    let source = name.map(|name| app.config.uploads.join(name));
    let made = PathBuf::from("card").join(format!("site-{}.jpg", name.unwrap_or("icon")));
    let draw = || {
        let picture = source.and_then(|path| std::fs::read(path).ok()).unwrap_or_else(|| assets::ICON.to_vec());
        card::preview_size(&picture)
    };
    let bytes = app.cached(made, draw).await?;
    Ok(file(bytes, "image/jpeg", A_DAY))
}

pub async fn font(State(app): State<Arc<App>>, visitor: Visitor, Path(name): Path<String>) -> Result<Response> {
    let wanted = name.strip_suffix(".ttf").ok_or_else(Error::not_found)?;
    if wanted.starts_with("all-") {
        return Ok(packed(&visitor, PACKED, "font/ttf", assets::WHOLE_FONT.contains(&name)));
    }
    // Someone with a page from before the last change still asks for the font it names. The
    // current one has the same letters and the new ones, so it does the job.
    let font = &app.library().font;
    Ok(packed(&visitor, &font.packed, "font/ttf", wanted == font.hash))
}

pub async fn app(visitor: Visitor, Path(name): Path<String>) -> Result<Response> {
    match assets::app_file(&name) {
        Some((bytes, kind)) => Ok(packed(&visitor, bytes, kind, true)),
        None if name.ends_with(".js") => Ok(file(OUTDATED.into(), "text/javascript; charset=utf-8", NEVER)),
        None => Err(Error::not_found()),
    }
}

pub async fn style(State(app): State<Arc<App>>, visitor: Visitor, Path(name): Path<String>) -> Result<Response> {
    let wanted = name.strip_suffix(".css").ok_or_else(Error::not_found)?;
    let library = app.library();
    let desk = wanted.strip_prefix("desk-");
    let (hash, sheet) = if desk.is_some() { &*assets::DESK } else { &library.styles };
    Ok(packed(&visitor, sheet, "text/css; charset=utf-8", desk.unwrap_or(wanted) == hash))
}

pub async fn icon() -> Response {
    file(assets::ICON.to_vec(), "image/png", A_DAY)
}

pub async fn favicon() -> Response {
    file(assets::FAVICON.to_vec(), "image/png", A_DAY)
}

pub async fn comic() -> Response {
    file(assets::COMIC.to_vec(), "image/jpeg", A_DAY)
}

pub async fn padoru() -> Response {
    file(assets::PADORU.to_vec(), "image/webp", A_DAY)
}

pub async fn google_verification() -> Response {
    file(assets::GOOGLE.to_vec(), "text/html; charset=utf-8", A_DAY)
}
