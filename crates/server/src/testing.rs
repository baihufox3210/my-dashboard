//! Helpers for tests.

use crate::app::App;
use crate::config::Config;
use crate::db::Db;
use crate::db::posts::{self, Fields, Kind};
use crate::http::router;
use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request};
use http_body_util::BodyExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tower::ServiceExt;

/// A new directory that is removed when the test ends.
pub struct Directory(PathBuf);

impl std::ops::Deref for Directory {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn directory() -> Directory {
    let path = std::env::temp_dir().join(format!("baihu-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&path).unwrap();
    Directory(path)
}

/// A small picture as a file. Another number is another picture.
pub fn drawing(width: u32, height: u32, number: u8) -> Vec<u8> {
    let picture =
        image::RgbImage::from_fn(width, height, |x, y| image::Rgb([(x * 255 / width) as u8, (y * 255 / height) as u8, number * 40]));
    let mut file = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut file, image::ImageFormat::Png).unwrap();
    file.into_inner()
}

pub struct TestDb {
    db: Db,
    _directory: Directory,
}

impl std::ops::Deref for TestDb {
    type Target = Db;
    fn deref(&self) -> &Db {
        &self.db
    }
}

pub fn database() -> TestDb {
    let directory = directory();
    TestDb { db: Db::open(&directory.join("test.db")).unwrap(), _directory: directory }
}

/// The whole site on an empty directory, asked through its router like a browser would.
pub struct Site {
    pub app: Arc<App>,
    router: Router,
    _directory: Directory,
}

pub struct Answer {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl Answer {
    pub fn header(&self, name: &str) -> &str {
        self.headers.get(name).and_then(|value| value.to_str().ok()).unwrap_or_default()
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).unwrap_or_default()
    }
}

pub const USERNAME: &str = "tester";
pub const PASSWORD: &str = "correct-horse-battery";

pub fn site() -> Site {
    site_with(&[])
}

pub fn site_with(settings: &[(&str, &str)]) -> Site {
    let directory = directory();
    let config = Config::from_values(&directory, |key| match key {
        "ADMIN_USERNAME" => Some(USERNAME.into()),
        "ADMIN_PASSWORD" => Some(PASSWORD.into()),
        _ => settings.iter().find(|(name, _)| *name == key).map(|(_, value)| (*value).to_owned()),
    })
    .unwrap();
    std::fs::create_dir_all(&config.data).unwrap();
    std::fs::create_dir_all(&config.uploads).unwrap();
    let db = Db::open(&config.database()).unwrap();
    let app = Arc::new(App::open(config, db).unwrap());
    Site { router: router(app.clone()), app, _directory: directory }
}

impl Site {
    /// Publishes a post and returns its id.
    pub async fn publish(&self, kind: Kind, fields: Fields) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        let saved = id.clone();
        self.app.db.write(move |c| posts::publish(c, &saved, kind, fields, crate::now())).await.unwrap();
        self.app.refresh().await.unwrap();
        id
    }

    pub async fn send(&self, request: Request<Body>) -> Answer {
        let response = self.router.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        Answer { status: parts.status.as_u16(), headers: parts.headers, body: body.collect().await.unwrap().to_bytes().to_vec() }
    }

    /// Asks for a page like a browser does when an address is opened.
    pub async fn get(&self, path: &str) -> Answer {
        self.get_as(path, "").await
    }

    pub async fn get_as(&self, path: &str, cookie: &str) -> Answer {
        self.send(Request::get(path).header("accept", "text/html,*/*").header("cookie", cookie).body(Body::empty()).unwrap()).await
    }

    /// Sends a form from a page of this site.
    pub async fn post(&self, path: &str, form: &str) -> Answer {
        self.post_as(path, form, "").await
    }

    pub async fn post_as(&self, path: &str, form: &str, cookie: &str) -> Answer {
        let request = Request::post(path)
            .header("accept", "text/html,*/*")
            .header("host", "localhost")
            .header("origin", "http://localhost")
            .header("content-type", "application/x-www-form-urlencoded")
            .header("cookie", cookie);
        self.send(request.body(Body::from(form.to_owned())).unwrap()).await
    }

    /// Signs in as the owner and returns the cookie.
    pub async fn sign_in(&self) -> String {
        let answer = self.post("/login", &format!("username={USERNAME}&password={PASSWORD}")).await;
        assert_eq!(answer.status, 303, "{}", answer.text());
        answer.header("set-cookie").split(';').next().unwrap().to_owned()
    }
}
