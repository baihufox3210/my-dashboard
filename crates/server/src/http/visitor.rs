//! Who is asking: their address, what they chose, and the public address of the site.

use crate::app::App;
use crate::config::Config;
use crate::error::Error;
use crate::geo::Hints;
use axum::extract::{ConnectInfo, FromRequestParts, Request};
use axum::http::request::Parts;
use axum::http::{HeaderMap, header};
use baihu_core::sky::Sky;
use sha2::{Digest, Sha256};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

pub const SESSION_COOKIE: &str = "admin_session";
/// Visitors signed in with GitHub, kept apart from the owner's session.
pub const GUEST_COOKIE: &str = "guest_session";
pub const SKY_COOKIE: &str = "sky";

#[derive(Clone, Debug)]
pub struct Visitor {
    pub ip: IpAddr,
    /// Such as `https://example.com`, without a slash at the end.
    pub base: String,
    /// The sky the visitor picked, if they did.
    pub sky: Option<Sky>,
    /// Hash of the session cookie. Whether it is a valid session is up to the database.
    pub token: Option<String>,
    /// Hash of the cookie of a visitor signed in with GitHub.
    pub guest: Option<String>,
    pub agent: String,
    pub hints: Hints,
    /// Path and query, to come back to after signing in.
    pub address: String,
    pub wants_page: bool,
    /// Whether they come from somewhere else or load the page again, as far as the browser says.
    pub arrives: bool,
    pub accepts_brotli: bool,
}

fn text<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name)?.to_str().ok().map(str::trim).filter(|value| !value.is_empty())
}

/// Header values are Latin-1 to HTTP, but Cloudflare puts UTF-8 city names in them.
fn utf8(headers: &HeaderMap, name: &str) -> Option<String> {
    let bytes = headers.get(name)?.as_bytes();
    std::str::from_utf8(bytes).ok().map(|value| value.trim().to_owned()).filter(|value| !value.is_empty())
}

pub fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .find_map(|pair| pair.trim().strip_prefix(name)?.strip_prefix('='))
}

fn private(address: IpAddr) -> bool {
    match address.to_canonical() {
        IpAddr::V4(v4) => {
            v4.is_private() || v4.is_loopback() || v4.is_link_local() || (v4.octets()[0] == 100 && v4.octets()[1] & 0xc0 == 64)
        }
        IpAddr::V6(v6) => v6.is_loopback() || v6.is_unique_local() || v6.is_unicast_link_local(),
    }
}

/// Only a trusted proxy may say who the visitor is. nginx in a container sees Docker's gateway
/// instead of the visitor, so a private address from it gives way to the one Cloudflare sends.
fn address(peer: IpAddr, headers: &HeaderMap, config: &Config) -> IpAddr {
    if !config.trusts(peer) {
        return peer.to_canonical();
    }
    let read = |name| text(headers, name).and_then(|value| value.parse::<IpAddr>().ok());
    let real = read("x-real-ip");
    let found = match real {
        Some(address) if !private(address) => real,
        _ => read("cf-connecting-ip").or(real),
    };
    found.unwrap_or(peer).to_canonical()
}

fn arrives(headers: &HeaderMap) -> bool {
    let again = text(headers, "cache-control").is_some_and(|wish| wish.contains("max-age=0") || wish.contains("no-cache"));
    text(headers, "sec-fetch-dest") == Some("document") && (again || text(headers, "sec-fetch-site") != Some("same-origin"))
}

pub fn hash_token(token: &str) -> String {
    Sha256::digest(token).iter().map(|byte| format!("{byte:02x}")).collect()
}

impl Visitor {
    pub fn read(app: &App, request: &Request) -> Self {
        let headers = request.headers();
        let config = &app.config;
        let peer = request.extensions().get::<ConnectInfo<SocketAddr>>().map_or(IpAddr::V4(Ipv4Addr::LOCALHOST), |info| info.0.ip());
        let trusted = config.trusts(peer);
        let base = if config.site_url.is_empty() {
            let https = trusted && text(headers, "x-forwarded-proto").is_some_and(|proto| proto.starts_with("https"));
            format!("{}://{}", if https { "https" } else { "http" }, text(headers, "host").unwrap_or("localhost"))
        } else {
            config.site_url.clone()
        };
        let number = |name| text(headers, name).and_then(|value| value.parse::<f64>().ok());
        let hints = if trusted {
            Hints {
                country: text(headers, "cf-ipcountry").or_else(|| text(headers, "x-geo-country")).map(Into::into),
                region: utf8(headers, "cf-region"),
                city: utf8(headers, "cf-ipcity"),
                point: number("cf-iplatitude").zip(number("cf-iplongitude")),
            }
        } else {
            Hints::default()
        };
        Self {
            ip: address(peer, headers, config),
            base,
            sky: cookie(headers, SKY_COOKIE).and_then(Sky::from_key),
            token: cookie(headers, SESSION_COOKIE).filter(|token| token.len() == 64).map(hash_token),
            guest: cookie(headers, GUEST_COOKIE).filter(|token| token.len() == 64).map(hash_token),
            agent: text(headers, "user-agent").unwrap_or_default().chars().take(400).collect(),
            hints,
            address: request.uri().path_and_query().map_or_else(|| "/".into(), ToString::to_string),
            wants_page: text(headers, "accept").is_some_and(|accept| accept.contains("text/html")),
            arrives: arrives(headers),
            accepts_brotli: text(headers, "accept-encoding")
                .is_some_and(|accept| accept.split(',').any(|part| part.trim().starts_with("br"))),
        }
    }

    pub fn secure(&self) -> bool {
        self.base.starts_with("https://")
    }
}

impl<S: Sync> FromRequestParts<S> for Visitor {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Error> {
        parts.extensions.get::<Self>().cloned().ok_or_else(|| Error::internal("the visitor middleware did not run"))
    }
}

/// Browser, operating system and kind of device, as far as the user agent says.
pub fn describe_agent(agent: &str) -> (&'static str, &'static str, &'static str) {
    let lower = agent.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| lower.contains(word));
    let browser = match () {
        () if lower.is_empty() => "未知",
        () if has(&["bot", "crawl", "spider", "slurp", "preview", "headless"]) => "Bot",
        () if has(&["edg/", "edge/", "edga/", "edgios/"]) => "Edge",
        () if has(&["opr/", "opera"]) => "Opera",
        () if has(&["samsungbrowser"]) => "Samsung Internet",
        () if has(&["firefox", "fxios"]) => "Firefox",
        () if has(&["chrome", "crios", "chromium"]) => "Chrome",
        () if has(&["safari"]) => "Safari",
        () => "其他",
    };
    let system = match () {
        () if lower.is_empty() => "未知",
        () if has(&["windows"]) => "Windows",
        () if has(&["iphone", "ipad", "ipod"]) => "iOS",
        () if has(&["android"]) => "Android",
        () if has(&["mac os x", "macintosh"]) => "macOS",
        () if has(&["cros"]) => "ChromeOS",
        () if has(&["linux"]) => "Linux",
        () => "其他",
    };
    let device = if has(&["ipad", "tablet"]) {
        "tablet"
    } else if has(&["mobile", "iphone", "ipod", "android"]) {
        "mobile"
    } else {
        "desktop"
    };
    (browser, system, device)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn config(trusted: &str) -> Config {
        Config::from_values(Path::new("/x"), |key| (key == "TRUSTED_PROXY_IP").then(|| trusted.into())).unwrap()
    }

    fn found(peer: &str, headers: &[(&'static str, &str)]) -> String {
        let headers: HeaderMap =
            headers.iter().map(|(name, value)| (header::HeaderName::from_static(name), value.parse().unwrap())).collect();
        address(peer.parse().unwrap(), &headers, &config("172.17.0.2")).to_string()
    }

    #[test]
    fn addresses() {
        let (real, cloudflare) = (("x-real-ip", "203.0.113.7"), ("cf-connecting-ip", "198.51.100.9"));
        assert_eq!(found("172.17.0.2", &[real, cloudflare]), "203.0.113.7");
        assert_eq!(found("172.17.0.2", &[("x-real-ip", "172.17.0.1"), cloudflare]), "198.51.100.9", "Docker's gateway is not a visitor");
        assert_eq!(found("172.17.0.2", &[("x-real-ip", "172.17.0.1")]), "172.17.0.1");
        assert_eq!(found("172.17.0.2", &[]), "172.17.0.2");
        assert_eq!(found("172.17.0.9", &[real, cloudflare]), "172.17.0.9", "others cannot claim an address");
        assert_eq!(found("::ffff:172.17.0.2", &[("x-real-ip", "::ffff:203.0.113.7")]), "203.0.113.7");
    }

    #[test]
    fn arrivals() {
        let arrives = |headers: &[(&'static str, &str)]| {
            super::arrives(&headers.iter().map(|(name, value)| (header::HeaderName::from_static(name), value.parse().unwrap())).collect())
        };
        let (page, here) = (("sec-fetch-dest", "document"), ("sec-fetch-site", "same-origin"));
        assert!(arrives(&[page, ("sec-fetch-site", "none")]), "a typed address");
        assert!(arrives(&[page, ("sec-fetch-site", "cross-site")]), "a link from another site");
        assert!(arrives(&[page, here, ("cache-control", "max-age=0")]), "loaded again");
        assert!(!arrives(&[page, here]), "a link from another page of the site");
        assert!(!arrives(&[("sec-fetch-dest", "empty"), here]), "opened in place");
        assert!(!arrives(&[]), "programs that do not say");
    }

    #[test]
    fn cookies() {
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, "a=1; admin_session=abc; sky=night".parse().unwrap());
        assert_eq!(cookie(&headers, SESSION_COOKIE), Some("abc"));
        assert_eq!(cookie(&headers, SKY_COOKIE), Some("night"));
        assert_eq!(cookie(&headers, "admin"), None);
    }

    #[test]
    fn agents() {
        let iphone = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1";
        assert_eq!(describe_agent(iphone), ("Safari", "iOS", "mobile"));
        let edge =
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0";
        assert_eq!(describe_agent(edge), ("Edge", "Windows", "desktop"));
        assert_eq!(describe_agent("Googlebot/2.1"), ("Bot", "其他", "desktop"));
        assert_eq!(describe_agent(""), ("未知", "未知", "desktop"));
    }
}
