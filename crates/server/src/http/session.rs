//! Signing in and out. The browser holds a random token; the database only its hash.

use super::limits::Action;
use super::visitor::{SESSION_COOKIE, Visitor, describe_agent, hash_token};
use crate::app::App;
use crate::db::{random_token, visits};
use crate::error::{Error, Result};
use axum::extract::{FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Redirect, Response};
use baihu_core::time::DAY;
use sha2::{Digest, Sha256};
use std::sync::Arc;

const LASTS: i64 = 14 * DAY;

/// Proof that the request comes from the owner. `guard` puts it there, so a handler that asks for
/// it cannot be reached any other way.
#[derive(Clone)]
pub struct Admin {
    /// Hash of the session's token.
    pub token: String,
}

/// Whether the visitor's session is valid. Asks the database only when there is a cookie.
pub async fn signed_in(app: &App, visitor: &Visitor) -> Result<bool> {
    let Some(token) = visitor.token.clone() else { return Ok(false) };
    app.db.read(move |c| visits::session_until(c, &token, crate::now())).await.map(|until| until.is_some())
}

/// Lets only the owner through, before anything of the request is read.
pub async fn guard(State(app): State<Arc<App>>, visitor: Visitor, mut request: Request, next: Next) -> Result<Response> {
    if signed_in(&app, &visitor).await?
        && let Some(token) = visitor.token
    {
        request.extensions_mut().insert(Admin { token });
        let mut response = next.run(request).await;
        response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
        return Ok(response);
    }
    if request.method() == Method::GET && visitor.wants_page {
        let next = crate::pages::public::encode(&visitor.address);
        return Ok(Redirect::to(&format!("/login?next={next}")).into_response());
    }
    Err(Error::new(StatusCode::UNAUTHORIZED, "登入過期了，請重新登入。"))
}

impl<S: Sync> FromRequestParts<S> for Admin {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self> {
        parts.extensions.get::<Self>().cloned().ok_or_else(|| Error::internal("this address is not guarded"))
    }
}

fn cookie(visitor: &Visitor, token: &str, seconds: i64) -> String {
    let secure = if visitor.secure() { "; Secure" } else { "" };
    format!("{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={seconds}{secure}")
}

/// Compares hashes, so the time it takes says nothing about how much of the value was right.
fn same(given: &str, expected: &str) -> bool {
    let (a, b) = (Sha256::digest(given), Sha256::digest(expected));
    a.iter().zip(b.iter()).fold(0, |difference, (a, b)| difference | (a ^ b)) == 0
}

pub fn credentials_match(app: &App, username: &str, password: &str) -> bool {
    let (name, word) = (same(username, &app.config.username), same(password, &app.config.password));
    name && word
}

/// Starts a session and returns the cookie for it.
pub async fn start(app: &App, visitor: &Visitor) -> Result<String> {
    let token = random_token();
    let now = crate::now();
    let (browser, system, _) = describe_agent(&visitor.agent);
    let session = visits::Session {
        token: hash_token(&token),
        ip: visitor.ip.to_string(),
        browser: format!("{browser}，{system}"),
        created_at: now,
        expires_at: now + LASTS,
    };
    app.db.write(move |c| visits::add_session(c, &session)).await?;
    app.limits.forget(Action::FailedSignIn, visitor.ip);
    tracing::info!(ip = %visitor.ip, "signed in");
    Ok(cookie(visitor, &token, LASTS / 1000))
}

pub async fn sign_out(State(app): State<Arc<App>>, visitor: Visitor) -> Result<Response> {
    if let Some(token) = visitor.token.clone() {
        app.db.write(move |c| visits::end_session(c, &token)).await?;
    }
    Ok(([(header::SET_COOKIE, cookie(&visitor, "", 0))], Redirect::to("/")).into_response())
}

/// Only paths on this site, so a link to the sign-in page cannot send anyone elsewhere.
pub fn safe_next(next: &str) -> &str {
    if next.starts_with('/') && !next.starts_with("//") && !next.contains(['\\', '\r', '\n']) { next } else { "/admin" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_on_this_site() {
        assert_eq!(safe_next("/admin/visits?days=7"), "/admin/visits?days=7");
        for bad in ["", "https://evil.example", "//evil.example", "/\\evil.example", "/a\r\nx: y"] {
            assert_eq!(safe_next(bad), "/admin", "{bad}");
        }
    }

    #[test]
    fn compares() {
        assert!(same("正確", "正確") && !same("正確", "正確 ") && !same("", "x"));
    }
}
