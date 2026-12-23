//! Signing in with GitHub on the guestbook, so a message carries the name of whoever wrote it.
//! Visitors who do not sign in can still write, and their messages are anonymous.

use super::site::view;
use super::visitor::{GUEST_COOKIE, Visitor, cookie, hash_token};
use crate::app::App;
use crate::config::GitHub;
use crate::db::guestbook::{self, Guest};
use crate::db::random_token;
use crate::error::{Error, Result};
use crate::faces;
use crate::pages::public::{self, encode};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, header};
use axum::response::{AppendHeaders, IntoResponse, Redirect, Response};
use baihu_core::limits::GUEST_NAME;
use baihu_core::text;
use baihu_core::time::DAY;
use serde::Deserialize;
use serde_json::Value;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

const LASTS: i64 = 30 * DAY;
/// Proves that the visitor coming back from GitHub is the one who left from here.
const STATE_COOKIE: &str = "github_state";
const STATE_PATH: &str = "/guestbook/github";
/// Seconds. Some have to look for their password first, or for the second factor.
const STATE_LASTS: i64 = 3_600;
/// In front of the state of those who had to start again, so that nobody goes round in circles.
const AGAIN: &str = "again-";
/// The pictures of people are a few thousand bytes.
const PICTURE_BYTES: u64 = 1024 * 1024;
/// How long somebody who signs in waits for their picture. After that it comes with a later page.
const PATIENCE: Duration = Duration::from_secs(1);

fn set_cookie(visitor: &Visitor, name: &str, value: &str, path: &str, seconds: i64) -> (header::HeaderName, String) {
    let secure = if visitor.secure() { "; Secure" } else { "" };
    (header::SET_COOKIE, format!("{name}={value}; Path={path}; HttpOnly; SameSite=Lax; Max-Age={seconds}{secure}"))
}

fn back_address(visitor: &Visitor) -> String {
    format!("{}/guestbook/github/back", visitor.base)
}

fn configured(app: &App) -> Result<GitHub> {
    app.config.github.clone().ok_or_else(Error::not_found)
}

/// Who is signed in with GitHub, if anyone.
pub async fn guest(app: &App, visitor: &Visitor) -> Result<Option<Guest>> {
    let Some(token) = visitor.guest.clone() else { return Ok(None) };
    if app.config.github.is_none() {
        return Ok(None);
    }
    app.db.read(move |c| guestbook::guest(c, &token, crate::now())).await
}

#[derive(Deserialize)]
pub struct Start {
    again: Option<String>,
}

pub async fn start(State(app): State<Arc<App>>, visitor: Visitor, Query(start): Query<Start>) -> Result<Response> {
    let github = configured(&app)?;
    let state = format!("{}{}", start.again.map_or("", |_| AGAIN), random_token());
    let to = format!(
        "https://github.com/login/oauth/authorize?client_id={}&redirect_uri={}&state={state}",
        encode(&github.client_id),
        encode(&back_address(&visitor)),
    );
    Ok((AppendHeaders([set_cookie(&visitor, STATE_COOKIE, &state, STATE_PATH, STATE_LASTS)]), Redirect::to(&to)).into_response())
}

#[derive(Deserialize)]
pub struct Back {
    code: Option<String>,
    state: Option<String>,
}

/// GitHub sends the visitor here. Not every browser sends the cookies of this site on a way that
/// began on another one, so nothing is checked yet: a page of this site leads on to `sign_in`.
pub async fn back(State(app): State<Arc<App>>, visitor: Visitor, Query(back): Query<Back>) -> Result<Response> {
    configured(&app)?;
    // Turned down on GitHub, or came here some other way.
    let Some(code) = back.code.filter(|code| !code.is_empty()) else {
        let forget_state = set_cookie(&visitor, STATE_COOKIE, "", STATE_PATH, 0);
        return Ok((AppendHeaders([forget_state]), Redirect::to("/guestbook")).into_response());
    };
    let to = format!("/guestbook/github/in?code={}&state={}", encode(&code), encode(&back.state.unwrap_or_default()));
    Ok(([(header::CACHE_CONTROL, "no-store")], public::passage(&view(app, visitor).await?, &to)).into_response())
}

pub async fn sign_in(State(app): State<Arc<App>>, visitor: Visitor, headers: HeaderMap, Query(back): Query<Back>) -> Result<Response> {
    let github = configured(&app)?;
    let (code, state) = (back.code.unwrap_or_default(), back.state.unwrap_or_default());
    let expected = cookie(&headers, STATE_COOKIE).unwrap_or_default();
    if expected.is_empty() || state != expected {
        tracing::warn!(missing = expected.is_empty(), agent = visitor.agent, "somebody came back from GitHub without the right state");
        // They may have left from a page without https, where the cookie cannot be kept. This time it can.
        if !state.starts_with(AGAIN) {
            return Ok(Redirect::to("/guestbook/github?again").into_response());
        }
        return Err(Error::invalid("瀏覽器沒有留住登入用的 Cookie。請允許這個網站使用 Cookie，再按一次「用 GitHub 登入」。"));
    }
    let address = back_address(&visitor);
    let (id, guest) =
        tokio::task::spawn_blocking(move || ask_github(&github, &code, &address)).await.map_err(Error::internal)?.map_err(|problem| {
            tracing::warn!(problem, "GitHub sign-in failed");
            Error::new(axum::http::StatusCode::BAD_GATEWAY, "GitHub 沒有回應，請稍後再試一次。")
        })?;
    let (shared, login) = (app.clone(), guest.login.clone());
    let face = tokio::task::spawn_blocking(move || fetch_face(&shared, id, &login));
    let token = random_token();
    let (hashed, now, login) = (hash_token(&token), crate::now(), guest.login.clone());
    app.db.write(move |c| guestbook::add_guest(c, &hashed, id, &guest, now, now + LASTS)).await?;
    tracing::info!(login, ip = %visitor.ip, "guest signed in with GitHub");
    let _ = tokio::time::timeout(PATIENCE, face).await;
    let forget_state = set_cookie(&visitor, STATE_COOKIE, "", STATE_PATH, 0);
    let session = set_cookie(&visitor, GUEST_COOKIE, &token, "/", LASTS / 1000);
    Ok((AppendHeaders([forget_state, session]), Redirect::to("/guestbook")).into_response())
}

pub async fn sign_out(State(app): State<Arc<App>>, visitor: Visitor) -> Result<Response> {
    if let Some(token) = visitor.guest.clone() {
        app.db.write(move |c| guestbook::end_guest(c, &token)).await?;
    }
    Ok((AppendHeaders([set_cookie(&visitor, GUEST_COOKIE, "", "/", 0)]), Redirect::to("/guestbook")).into_response())
}

// ring is deprecated only for lacking post-quantum key exchange. aws-lc-rs, which has it, needs a C
// toolchain for the musl build, which is too much for a few short calls to GitHub.
#[allow(deprecated)]
fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        let tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::Rustls)
            .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .build();
        ureq::Agent::config_builder()
            .tls_config(tls)
            .https_only(!cfg!(test))
            .timeout_global(Some(Duration::from_secs(10)))
            .build()
            .new_agent()
    })
}

/// The picture behind an address of GitHub, or nothing when the account has none that can be used.
pub fn picture(address: &str) -> std::result::Result<Option<Vec<u8>>, String> {
    if cfg!(test) && !address.starts_with("http://127.0.0.1") {
        return Err("tests ask nobody outside".into());
    }
    let request = agent().get(address).config().timeout_global(Some(Duration::from_secs(4))).build();
    match request.call().and_then(|mut response| response.body_mut().with_config().limit(PICTURE_BYTES).read_to_vec()) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(ureq::Error::StatusCode(404 | 410) | ureq::Error::BodyExceedsLimit(_)) => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

/// Without a picture they are signed in all the same, and the hourly job tries again.
fn fetch_face(app: &App, id: i64, login: &str) {
    let found = picture(&format!("https://avatars.githubusercontent.com/u/{id}?s={}", faces::WIDTH));
    let kept = found.map(|found| found.map(|bytes| app.faces.keep(login, &bytes, crate::now())));
    match kept {
        Ok(None | Some(Ok(()))) => {}
        Ok(Some(Err(error))) => tracing::warn!(login, "no use for the picture of a guest: {error}"),
        Err(problem) => tracing::warn!(login, problem, "could not fetch the picture of a guest"),
    }
}

/// Trades the code GitHub gave the visitor for their account. Only public details are asked for.
fn ask_github(github: &GitHub, code: &str, back: &str) -> std::result::Result<(i64, Guest), String> {
    let answer: Value = agent()
        .post("https://github.com/login/oauth/access_token")
        .header("Accept", "application/json")
        .send_form([
            ("client_id", github.client_id.as_str()),
            ("client_secret", github.client_secret.as_str()),
            ("code", code),
            ("redirect_uri", back),
        ])
        .and_then(|mut response| response.body_mut().read_json())
        .map_err(|error| error.to_string())?;
    let access = answer["access_token"].as_str().ok_or_else(|| format!("no access token: {}", answer["error"]))?;
    let user: Value = agent()
        .get("https://api.github.com/user")
        .header("Accept", "application/vnd.github+json")
        .header("Authorization", &format!("Bearer {access}"))
        .header("User-Agent", "baihu-guestbook")
        .call()
        .and_then(|mut response| response.body_mut().read_json())
        .map_err(|error| error.to_string())?;
    account(&user).ok_or_else(|| "GitHub did not say who it is".into())
}

/// The account in GitHub's answer, with a name short enough for the guestbook.
fn account(user: &Value) -> Option<(i64, Guest)> {
    let id = user["id"].as_i64()?;
    let login = user["login"].as_str().filter(|login| !login.is_empty() && login.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))?;
    let name = user["name"].as_str().map(text::squeeze).filter(|name| !name.chars().any(char::is_control) && !name.is_empty());
    let name = name.unwrap_or_else(|| login.to_owned()).chars().take(GUEST_NAME).collect();
    Some((id, Guest { login: login.to_owned(), name }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_accounts() {
        let (id, guest) = account(&json!({ "id": 1, "login": "octocat", "name": "  The   Octocat " })).unwrap();
        assert_eq!((id, guest.login.as_str(), guest.name.as_str()), (1, "octocat", "The Octocat"));
        assert_eq!(account(&json!({ "id": 2, "login": "a-b", "name": null })).unwrap().1.name, "a-b");
        assert_eq!(account(&json!({ "id": 3, "login": "x", "name": "字".repeat(40) })).unwrap().1.name.chars().count(), GUEST_NAME);
        assert!(account(&json!({ "id": 4, "login": "../evil" })).is_none());
        assert!(account(&json!({ "login": "octocat" })).is_none());
    }

    /// Asks a stand-in for GitHub, where the address of an account leads on to its picture.
    #[test]
    fn fetches_pictures() {
        use std::io::{BufRead, BufReader, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", server.local_addr().unwrap());
        std::thread::spawn(move || {
            let large = "x".repeat(PICTURE_BYTES as usize + 1);
            for mut stream in server.incoming().flatten() {
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines().map_while(std::result::Result::ok);
                let asked = lines.next().unwrap_or_default();
                lines.take_while(|line| !line.is_empty()).for_each(drop);
                let (status, place, body) = match asked.split(' ').nth(1) {
                    Some("/octocat.png?size=132") => ("302 Found", "/u/1", ""),
                    Some("/u/1") => ("200 OK", "", "a picture"),
                    Some("/large.png") => ("200 OK", "", large.as_str()),
                    Some("/gone.png") => ("404 Not Found", "", "nobody"),
                    _ => ("503 Service Unavailable", "", ""),
                };
                let head = format!("HTTP/1.1 {status}\r\nlocation: {place}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(body.as_bytes()));
            }
        });
        let ask = |path: &str| picture(&format!("{base}{path}"));
        assert_eq!(ask("/octocat.png?size=132"), Ok(Some(b"a picture".to_vec())));
        assert_eq!((ask("/gone.png"), ask("/large.png")), (Ok(None), Ok(None)));
        assert!(ask("/busy.png").is_err());
    }
}
